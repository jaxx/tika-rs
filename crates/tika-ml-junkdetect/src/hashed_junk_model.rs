// SPDX-License-Identifier: Apache-2.0

//! Port of `HashedJunkModel`: a hashed code point n-gram text-quality model
//! with two heads over one feature extractor.
//!
//! - **Pairwise** ([`compare`](HashedJunkModel::compare),
//!   [`pairwise_logit`](HashedJunkModel::pairwise_logit)): which of two
//!   decodes of the same bytes is the real text. Only differences between
//!   texts mean anything.
//! - **Pointwise** ([`score`](HashedJunkModel::score)): an absolute
//!   languageness logit, positive = clean, plus the worst 200-code-point
//!   window.
//!
//! Features: [`normalize`] the text, map whitespace to one space and digits
//! to `0`, pad with a space at each end, then hash every code point 1- to
//! maxN-gram into `2^log2Size` buckets (a unigram that is the space is
//! skipped). The hash constants are part of the format.
//!
//! File format (gzip, big-endian): magic `JUNKHNG1`, version byte, log2Size
//! byte, maxN byte; pairwise scale (float), `2^log2Size` int8 weights,
//! deferral threshold (float); pointwise scale (float), bias (float),
//! `2^log2Size` int8 weights; trained script count (int) and
//! `Character.UnicodeScript` names (modified UTF-8). No other format is
//! read.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Read, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use tika_core::java::lang::{UnicodeScript, is_digit, is_letter};
use tika_core::java::{java_is_space_char, java_is_whitespace};
use unicode_normalization::UnicodeNormalization;

pub const MAGIC: &[u8; 8] = b"JUNKHNG1";
pub const VERSION: u8 = 1;
pub const MIN_LOG2_SIZE: u32 = 16;
pub const MAX_LOG2_SIZE: u32 = 24;
pub const MIN_N: u32 = 1;
pub const MAX_N: u32 = 4;
pub const WINDOW: usize = 200;
pub const WINDOW_STEP: usize = 100;
pub const WINDOW_MIN_LETTERS: usize = 20;

const SEED: u64 = 0x9E3779B97F4A7C15;
const MIX: u64 = 0xBF58476D1CE4E5B9;
const FINAL: u64 = 0x94D049BB133111EB;

/// `HashedJunkModel`: immutable and thread-safe.
#[derive(Debug, Clone, PartialEq)]
pub struct HashedJunkModel {
    log2_size: u32,
    mask: u32,
    max_n: u32,
    pair_scale: f32,
    pair_weights: Vec<i8>,
    defer_threshold: f32,
    point_scale: f32,
    point_bias: f32,
    point_weights: Vec<i8>,
    scripts: BTreeSet<UnicodeScript>,
}

/// `validate`: why the header values are out of the format's range.
fn validate(
    log2_size: u32,
    max_n: u32,
    pair_scale: f32,
    defer_threshold: f32,
    point_scale: f32,
    point_bias: f32,
) -> Result<(), String> {
    if !(MIN_LOG2_SIZE..=MAX_LOG2_SIZE).contains(&log2_size) {
        return Err(format!(
            "log2Size {log2_size} not in [{MIN_LOG2_SIZE}, {MAX_LOG2_SIZE}]"
        ));
    }
    if !(MIN_N..=MAX_N).contains(&max_n) {
        return Err(format!("maxN {max_n} not in [{MIN_N}, {MAX_N}]"));
    }
    // Java: !(x > 0) || isInfinite(x), so NaN fails
    let positive = |x: f32| x.is_finite() && x > 0.0;
    if !positive(pair_scale) || !positive(point_scale) {
        return Err("scales must be finite and positive".to_string());
    }
    if !(defer_threshold.is_finite() && defer_threshold >= 0.0) {
        return Err("deferral threshold must be finite and non-negative".to_string());
    }
    if !point_bias.is_finite() {
        return Err("pointwise bias must be finite".to_string());
    }
    Ok(())
}

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

fn read_u8(r: &mut impl Read) -> io::Result<u8> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

fn read_f32(r: &mut impl Read) -> io::Result<f32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(f32::from_be_bytes(b))
}

fn read_i32(r: &mut impl Read) -> io::Result<i32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(i32::from_be_bytes(b))
}

fn read_weights(r: &mut impl Read, n: usize) -> io::Result<Vec<i8>> {
    let mut b = vec![0u8; n];
    r.read_exact(&mut b)?;
    Ok(b.into_iter().map(|x| x as i8).collect())
}

/// `DataInputStream.readUTF`: a two-byte length, then modified UTF-8 (the
/// script names are ASCII; Java's encodings of NUL and supplementary chars
/// are refused).
fn read_utf(r: &mut impl Read) -> io::Result<String> {
    let mut len = [0u8; 2];
    r.read_exact(&mut len)?;
    let mut b = vec![0u8; usize::from(u16::from_be_bytes(len))];
    r.read_exact(&mut b)?;
    String::from_utf8(b).map_err(|_| invalid("malformed input in readUTF"))
}

impl HashedJunkModel {
    /// `create(...)`: a model from trained, quantized weights; an error
    /// (Java `IllegalArgumentException`) for a value the format does not
    /// allow.
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        log2_size: u32,
        max_n: u32,
        pair_scale: f32,
        pair_weights: &[i8],
        defer_threshold: f32,
        point_scale: f32,
        point_bias: f32,
        point_weights: &[i8],
        trained_scripts: impl IntoIterator<Item = UnicodeScript>,
    ) -> Result<Self, String> {
        validate(
            log2_size,
            max_n,
            pair_scale,
            defer_threshold,
            point_scale,
            point_bias,
        )?;
        let size = 1usize << log2_size;
        if pair_weights.len() != size || point_weights.len() != size {
            return Err(format!("weight arrays must have length {size}"));
        }
        Ok(Self::new(
            log2_size,
            max_n,
            pair_scale,
            pair_weights.to_vec(),
            defer_threshold,
            point_scale,
            point_bias,
            point_weights.to_vec(),
            trained_scripts.into_iter().collect(),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn new(
        log2_size: u32,
        max_n: u32,
        pair_scale: f32,
        pair_weights: Vec<i8>,
        defer_threshold: f32,
        point_scale: f32,
        point_bias: f32,
        point_weights: Vec<i8>,
        scripts: BTreeSet<UnicodeScript>,
    ) -> Self {
        HashedJunkModel {
            log2_size,
            mask: (1u32 << log2_size) - 1,
            max_n,
            pair_scale,
            pair_weights,
            defer_threshold,
            point_scale,
            point_bias,
            point_weights,
            scripts,
        }
    }

    /// `load(Path)`.
    pub fn load_path(path: &Path) -> io::Result<Self> {
        Self::load(std::fs::File::open(path)?)
    }

    /// `load(InputStream)`: this exact format only, trailing bytes refused.
    pub fn load(raw: impl Read) -> io::Result<Self> {
        let mut r = io::BufReader::with_capacity(1 << 16, MultiGzDecoder::new(raw));
        let mut magic = [0u8; 8];
        r.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(invalid("not a hashed junk model (bad magic)"));
        }
        let version = read_u8(&mut r)?;
        if version != VERSION {
            return Err(invalid(format!(
                "unsupported hashed junk model version {version}"
            )));
        }
        let log2_size = u32::from(read_u8(&mut r)?);
        let max_n = u32::from(read_u8(&mut r)?);
        if !(MIN_LOG2_SIZE..=MAX_LOG2_SIZE).contains(&log2_size) {
            return Err(invalid(format!("log2Size {log2_size} out of range")));
        }
        let pair_scale = read_f32(&mut r)?;
        let pair = read_weights(&mut r, 1 << log2_size)?;
        let defer = read_f32(&mut r)?;
        let point_scale = read_f32(&mut r)?;
        let bias = read_f32(&mut r)?;
        let point = read_weights(&mut r, 1 << log2_size)?;
        let n_scripts = read_i32(&mut r)?;
        if n_scripts < 0 || n_scripts as usize > UnicodeScript::values().count() {
            return Err(invalid(format!("bad trained-script count {n_scripts}")));
        }
        let mut scripts = BTreeSet::new();
        for _ in 0..n_scripts {
            let name = read_utf(&mut r)?;
            let script = UnicodeScript::value_of(&name)
                .ok_or_else(|| invalid(format!("unknown script {name}")))?;
            scripts.insert(script);
        }
        let mut one = [0u8; 1];
        if r.read(&mut one)? != 0 {
            return Err(invalid("trailing bytes after hashed junk model"));
        }
        validate(log2_size, max_n, pair_scale, defer, point_scale, bias).map_err(invalid)?;
        Ok(Self::new(
            log2_size,
            max_n,
            pair_scale,
            pair,
            defer,
            point_scale,
            bias,
            point,
            scripts,
        ))
    }

    /// `write(OutputStream)`: the format [`load`](Self::load) reads (the
    /// gzip header is flate2's, not the JDK's; the payload is the same).
    pub fn write(&self, raw: impl Write) -> io::Result<()> {
        let mut gz = GzEncoder::new(raw, Compression::default());
        gz.write_all(MAGIC)?;
        gz.write_all(&[VERSION, self.log2_size as u8, self.max_n as u8])?;
        gz.write_all(&self.pair_scale.to_be_bytes())?;
        gz.write_all(
            &self
                .pair_weights
                .iter()
                .map(|&w| w as u8)
                .collect::<Vec<_>>(),
        )?;
        gz.write_all(&self.defer_threshold.to_be_bytes())?;
        gz.write_all(&self.point_scale.to_be_bytes())?;
        gz.write_all(&self.point_bias.to_be_bytes())?;
        gz.write_all(
            &self
                .point_weights
                .iter()
                .map(|&w| w as u8)
                .collect::<Vec<_>>(),
        )?;
        gz.write_all(&(self.scripts.len() as i32).to_be_bytes())?;
        for s in &self.scripts {
            gz.write_all(&(s.name().len() as u16).to_be_bytes())?;
            gz.write_all(s.name().as_bytes())?;
        }
        gz.finish()?;
        Ok(())
    }

    fn for_each_bucket(&self, u: &Units, sink: impl FnMut(usize, u32)) {
        for_each_bucket(u, self.mask, self.max_n, sink);
    }

    /// The model's buckets for `text`, sorted, with repeats.
    pub fn buckets(&self, text: &str) -> Vec<u32> {
        feature_buckets(text, self.log2_size, self.max_n).expect("the model's own sizes")
    }

    fn pair_sum(&self, u: &Units) -> i64 {
        let mut sum = 0i64;
        self.for_each_bucket(u, |_, b| sum += i64::from(self.pair_weights[b as usize]));
        sum
    }

    /// `pairValue(text)`: the scaled sum of the text's n-gram weights. Only
    /// differences between decodes of the same bytes mean anything.
    pub fn pair_value(&self, text: &str) -> f64 {
        f64::from(self.pair_scale) * self.pair_sum(&Units::new(text)) as f64
    }

    /// `compare(a, b)`: `a`'s pair value minus `b`'s; positive when `a`
    /// looks like the real text. Exactly antisymmetric, 0 for identical
    /// texts. Not a probability.
    pub fn compare(&self, a: &str, b: &str) -> f64 {
        let d = self.pair_sum(&Units::new(a)) - self.pair_sum(&Units::new(b));
        f64::from(self.pair_scale) * d as f64
    }

    /// `pairwiseLogit(a, b)`: [`compare`](Self::compare) divided by the L1
    /// norm of the texts' bucket-count difference; 0 when they hash to the
    /// same bag of buckets.
    pub fn pairwise_logit(&self, a: &str, b: &str) -> f64 {
        let (dot, l1) = self.pairwise_dot_and_l1(&Units::new(a), &Units::new(b));
        self.logit(dot, l1)
    }

    fn logit(&self, dot: i64, l1: i64) -> f64 {
        if l1 == 0 {
            0.0
        } else {
            f64::from(self.pair_scale) * dot as f64 / l1 as f64
        }
    }

    /// `pairwiseDifference(a, b)`: the number of n-grams one text has and
    /// the other lacks.
    pub fn pairwise_difference(&self, a: &str, b: &str) -> i64 {
        self.pairwise_dot_and_l1(&Units::new(a), &Units::new(b)).1
    }

    /// `features(text)`: a text's units and pairwise sum, computed once
    /// for several comparisons.
    pub fn features(&self, text: &str) -> Features {
        let units = Units::new(text);
        let pair_sum = self.pair_sum(&units);
        Features { units, pair_sum }
    }

    /// `pairValue(Features)`.
    pub fn features_pair_value(&self, f: &Features) -> f64 {
        f64::from(self.pair_scale) * f.pair_sum as f64
    }

    /// `pairwiseLogitAndDifference(a, b)`: the pairwise logit and the
    /// difference, in one pass.
    pub fn pairwise_logit_and_difference(&self, a: &Features, b: &Features) -> (f64, i64) {
        let (dot, l1) = self.pairwise_dot_and_l1(&a.units, &b.units);
        (self.logit(dot, l1), l1)
    }

    /// The bucket-count differences' dot product with the pairwise weights,
    /// and their L1 norm (Java: a per-thread open-addressing table; the
    /// integer sums do not depend on the order).
    fn pairwise_dot_and_l1(&self, ua: &Units, ub: &Units) -> (i64, i64) {
        let mut diff: HashMap<u32, i64> =
            HashMap::with_capacity((ua.n + ub.n) * self.max_n as usize);
        self.for_each_bucket(ua, |_, b| *diff.entry(b).or_default() += 1);
        self.for_each_bucket(ub, |_, b| *diff.entry(b).or_default() -= 1);
        let mut dot = 0i64;
        let mut l1 = 0i64;
        for (&bucket, &d) in &diff {
            if d != 0 {
                dot += d * i64::from(self.pair_weights[bucket as usize]);
                l1 += d.abs();
            }
        }
        (dot, l1)
    }

    /// `getDeferThreshold()`: the pairwise-logit margin below which the
    /// junk filter defers to a declared anchor.
    pub fn get_defer_threshold(&self) -> f32 {
        self.defer_threshold
    }

    pub fn get_max_n(&self) -> u32 {
        self.max_n
    }

    pub fn get_log2_size(&self) -> u32 {
        self.log2_size
    }

    /// `getTrainedScripts()`, in the enum's order.
    pub fn get_trained_scripts(&self) -> &BTreeSet<UnicodeScript> {
        &self.scripts
    }

    /// `score(text)`: the pointwise score; the logit is finite for any
    /// input.
    pub fn score(&self, text: &str) -> Score {
        let u = Units::new(text);
        let n = u.n;
        let mut cs = vec![0i64; n + 1];
        let mut cc = vec![0i32; n + 1];
        let mut cl = vec![0usize; n + 1];
        self.for_each_bucket(&u, |pos, b| {
            cs[pos + 1] += i64::from(self.point_weights[b as usize]);
            cc[pos + 1] += 1;
        });
        for i in 0..n {
            cs[i + 1] += cs[i];
            cc[i + 1] += cc[i];
            cl[i + 1] = cl[i] + usize::from(u.letter[i]);
        }
        let (bias, scale) = (f64::from(self.point_bias), f64::from(self.point_scale));
        let logit = if cc[n] == 0 {
            bias
        } else {
            bias + scale * cs[n] as f64 / f64::from(cc[n])
        };
        let mut min = f64::NAN;
        let mut windows = 0;
        let mut below = 0;
        let mut st = 0;
        while st < n {
            let en = n.min(st + WINDOW);
            if cl[en] - cl[st] >= WINDOW_MIN_LETTERS && cc[en] > cc[st] {
                let v = bias + scale * (cs[en] - cs[st]) as f64 / f64::from(cc[en] - cc[st]);
                windows += 1;
                if v < 0.0 {
                    below += 1;
                }
                // Math.min: NaN-free here
                min = if min.is_nan() { v } else { min.min(v) };
            }
            if en == n {
                break;
            }
            st += WINDOW_STEP;
        }
        // EnumMap: iterated in the enum's order
        let mut per_script: BTreeMap<UnicodeScript, usize> = BTreeMap::new();
        let mut letters = 0usize;
        let mut covered = 0usize;
        for i in 0..n {
            if !u.letter[i] {
                continue;
            }
            let s = UnicodeScript::of(u.cps[i]);
            if s == UnicodeScript::COMMON
                || s == UnicodeScript::INHERITED
                || s == UnicodeScript::UNKNOWN
            {
                continue;
            }
            letters += 1;
            if self.scripts.contains(&s) {
                covered += 1;
            }
            *per_script.entry(s).or_default() += 1;
        }
        let mut dominant = None;
        let mut best = 0;
        for (&s, &count) in &per_script {
            if count > best {
                best = count;
                dominant = Some(s);
            }
        }
        Score {
            logit,
            window_min: min,
            window_frac_below0: if windows == 0 {
                f64::NAN
            } else {
                f64::from(below) / f64::from(windows)
            },
            coverage: if letters == 0 {
                f64::NAN
            } else {
                covered as f64 / letters as f64
            },
            dominant_script: dominant,
        }
    }
}

/// `normalize(text)`: the normalization the corpus builder, the trainer and
/// the scorer share. Fullwidth ASCII becomes ASCII, halfwidth katakana and
/// hangul runs go through NFKC (which composes voiced marks), soft hyphens
/// go, then NFC. Other width and compatibility forms (`￥`) are kept.
/// Idempotent. (`unicode-normalization`'s Unicode version may differ from
/// the JDK's.)
pub fn normalize(text: &str) -> String {
    fold(text).nfc().collect()
}

/// `fold`: the chars it changes are all in the BMP, so a walk over chars
/// is Java's walk over UTF-16 units.
fn fold(t: &str) -> String {
    let changes = |c: char| c == '\u{AD}' || ('\u{FF01}'..='\u{FFDC}').contains(&c);
    if !t.chars().any(changes) {
        return t.to_string();
    }
    let halfwidth = |c: char| ('\u{FF61}'..='\u{FFDC}').contains(&c);
    let mut sb = String::with_capacity(t.len());
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{AD}' {
            continue;
        }
        if ('\u{FF01}'..='\u{FF5E}').contains(&c) {
            sb.push(char::from_u32(u32::from(c) - 0xFEE0).expect("ASCII"));
        } else if halfwidth(c) {
            let mut run = String::from(c);
            while let Some(&next) = chars.peek().filter(|&&n| halfwidth(n)) {
                run.push(next);
                chars.next();
            }
            sb.extend(run.nfkc());
        } else {
            sb.push(c);
        }
    }
    sb
}

/// Normalized, space-folded, digit-folded, space-padded code points, with
/// the letters flagged.
#[derive(Debug, Clone)]
struct Units {
    cps: Vec<u32>,
    letter: Vec<bool>,
    n: usize,
}

impl Units {
    fn new(text: &str) -> Units {
        let t = normalize(text);
        let mut cps = Vec::with_capacity(t.len() + 2);
        let mut letter = Vec::with_capacity(t.len() + 2);
        cps.push(u32::from(' '));
        letter.push(false);
        for c in t.chars() {
            let mut cp = u32::from(c);
            let is_letter = is_letter(cp);
            if java_is_whitespace(c) || java_is_space_char(c) {
                cp = u32::from(' ');
            } else if is_digit(cp) {
                cp = u32::from('0');
            }
            if cp == u32::from(' ') && cps.last() == Some(&u32::from(' ')) {
                continue;
            }
            letter.push(is_letter);
            cps.push(cp);
        }
        if cps.last() != Some(&u32::from(' ')) {
            cps.push(u32::from(' '));
            letter.push(false);
        }
        let n = cps.len();
        Units { cps, letter, n }
    }
}

/// Calls `sink` with the bucket of every n-gram starting at each position,
/// in order.
fn for_each_bucket(u: &Units, mask: u32, max_n: u32, mut sink: impl FnMut(usize, u32)) {
    let (cps, n) = (&u.cps, u.n);
    for i in 0..n {
        let mut h = SEED;
        let mut k = 0usize;
        while k < max_n as usize && i + k < n {
            h = (h ^ u64::from(cps[i + k])).wrapping_mul(MIX);
            h ^= h >> 31;
            if !(k == 0 && cps[i] == u32::from(' ')) {
                let bucket = ((h ^ (k as u64 + 1)).wrapping_mul(FINAL) >> 40) as u32 & mask;
                sink(i, bucket);
            }
            k += 1;
        }
    }
}

/// `featureBuckets(text, log2Size, maxN)`: the sorted bucket ids of every
/// n-gram in `text`, with repeats: the features a model of this size and
/// order sees. An error (Java `IllegalArgumentException`) for sizes out of
/// the format's range.
pub fn feature_buckets(text: &str, log2_size: u32, max_n: u32) -> Result<Vec<u32>, String> {
    if !(MIN_LOG2_SIZE..=MAX_LOG2_SIZE).contains(&log2_size) || !(MIN_N..=MAX_N).contains(&max_n) {
        return Err(format!("log2Size {log2_size} / maxN {max_n}"));
    }
    let u = Units::new(text);
    let mut out = Vec::with_capacity(u.n * max_n as usize);
    for_each_bucket(&u, (1 << log2_size) - 1, max_n, |_, b| out.push(b));
    out.sort_unstable();
    Ok(out)
}

/// `HashedJunkModel.Features`: a text's units and pairwise sum.
#[derive(Debug, Clone)]
pub struct Features {
    units: Units,
    pair_sum: i64,
}

/// `HashedJunkModel.Score`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Score {
    logit: f64,
    window_min: f64,
    window_frac_below0: f64,
    coverage: f64,
    dominant_script: Option<UnicodeScript>,
}

impl Score {
    /// The pointwise logit over the whole text; positive = clean.
    pub fn get_logit(&self) -> f64 {
        self.logit
    }

    /// The lowest logit over windows of 200 feature code points (step 100)
    /// holding at least 20 letters; NaN when there is none.
    pub fn get_window_min(&self) -> f64 {
        self.window_min
    }

    /// The share of qualifying windows below 0; NaN when there is none.
    pub fn get_window_frac_below0(&self) -> f64 {
        self.window_frac_below0
    }

    /// The share of script-bearing letters in trained scripts; NaN without
    /// such a letter.
    pub fn get_coverage(&self) -> f64 {
        self.coverage
    }

    /// The script with the most letters (the first in the enum's order on
    /// a tie), or `None` without a script-bearing letter.
    pub fn get_dominant_script(&self) -> Option<UnicodeScript> {
        self.dominant_script
    }
}
