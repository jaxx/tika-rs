// SPDX-License-Identifier: Apache-2.0

//! `HashedNgramModel`: the hashed byte n-gram charset model (format
//! `HNG2`).
//!
//! Features, all looked up as int8 embedding rows with a per-row float
//! scale:
//! - byte n-grams of each order that hold at least one non-text byte
//!   (outside printable ASCII, TAB, LF, CR); unigrams and dense bigrams
//!   index directly, wider orders are hashed;
//! - column channels over the first `colwin` bytes (all bytes): the byte
//!   at even offsets, the byte at odd offsets. These carry UTF-16/UTF-32
//!   alignment, which byte n-grams cannot see.
//!
//! Each channel is mean- and max-pooled, a log-count feature is appended,
//! then one ReLU hidden layer gives raw per-class logits (no softmax).
//! The float operations run in Java's order, so the logits are Java's.

use std::io::{self, Read};

const MAGIC_HNG2: i32 = 0x484E_4732;
const GOLD: u64 = 0x9E37_79B9_7F4A_7C15;
const POOL_MEAN: i32 = 1;
const POOL_MAX: i32 = 2;
const POOL_BOTH: i32 = 3;
/// Bounds header fields read from the model file.
const MAX_BITS: i32 = 24;
const MAX_DIM: i32 = 1024;
const MAX_CLASSES: i32 = 4096;
/// Probe bytes whose non-text positions are gathered at a time.
const BLOCK: usize = 4096;
const MAX_ORDER: i32 = 8;
/// Non-text bytes whose windows are always scored before the early-stop
/// check.
pub const CHECKPOINT_NON_TEXT: usize = 4096;
/// Logit lead of the top class at the checkpoint that stops full scoring.
const EARLY_STOP_MARGIN: f32 = 2.0;
/// Widest channel whose rows are tracked for max-pool dedup.
const MAX_SEEN_BITS: u32 = 16;

/// 1 for a byte outside printable ASCII, TAB, LF and CR.
const NON_TEXT: [usize; 256] = {
    let mut t = [1usize; 256];
    let mut b = 0x20;
    while b < 0x7F {
        t[b] = 0;
        b += 1;
    }
    t[b'\t' as usize] = 0;
    t[b'\n' as usize] = 0;
    t[b'\r' as usize] = 0;
    t
};

/// A loaded `HNG2` model. Read-only once built: scoring takes `&self`
/// and its scratch space is per call (Java: per thread).
#[derive(Debug)]
pub struct HashedNgramModel {
    labels: Vec<String>,
    n_orders: usize,
    max_n: isize,
    ascii_orders: usize,
    hidden: usize,
    input_dim: usize,
    width: usize,
    pool: i32,
    np: usize,
    n_cols: usize,
    colwin: usize,
    count_feature: bool,
    order: Vec<usize>,
    bits: Vec<u32>,
    dim: Vec<usize>,
    base: Vec<usize>,
    col_kind: Vec<usize>,
    row_scale: Vec<Vec<f32>>,
    emb: Vec<Vec<i8>>,
    /// hidden weights transposed to `[input][hidden]`
    w1t: Vec<f32>,
    b1: Vec<f32>,
    /// output weights transposed to `[hidden][class]`
    w2t: Vec<f32>,
    b2: Vec<f32>,
    /// per channel, the first bit of its rows in `Workspace::seen`, or
    /// `None` if too wide to track
    seen_base: Vec<Option<usize>>,
    seen_words: usize,
}

/// `DataInputStream` over the model bytes.
struct Data<'a>(&'a mut dyn Read);

impl Data<'_> {
    fn bytes(&mut self, n: usize) -> io::Result<Vec<u8>> {
        let mut b = vec![0u8; n];
        self.0.read_exact(&mut b)?;
        Ok(b)
    }

    fn int(&mut self) -> io::Result<i32> {
        let mut b = [0u8; 4];
        self.0.read_exact(&mut b)?;
        Ok(i32::from_be_bytes(b))
    }

    /// `readUTF()`: Java's modified UTF-8 (the labels are ASCII; a NUL
    /// written as `C0 80` or a supplementary char as two surrogates is
    /// refused).
    fn utf(&mut self) -> io::Result<String> {
        let mut len = [0u8; 2];
        self.0.read_exact(&mut len)?;
        let b = self.bytes(u16::from_be_bytes(len) as usize)?;
        String::from_utf8(b).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    fn floats(&mut self, k: usize) -> io::Result<Vec<f32>> {
        let b = self.bytes(4 * k)?;
        Ok(b.as_chunks::<4>()
            .0
            .iter()
            .map(|&c| f32::from_be_bytes(c))
            .collect())
    }

    fn emb(&mut self, n: usize) -> io::Result<Vec<i8>> {
        Ok(self.bytes(n)?.into_iter().map(|b| b as i8).collect())
    }
}

fn bad(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

fn checked(v: i32, min: i32, max: i32, what: &str) -> io::Result<i32> {
    if v < min || v > max {
        return Err(bad(format!("model {what} out of range: {v}")));
    }
    Ok(v)
}

fn transpose(m: &[f32], rows: usize, cols: usize) -> Vec<f32> {
    let mut t = vec![0f32; m.len()];
    for r in 0..rows {
        for c in 0..cols {
            t[c * rows + r] = m[r * cols + c];
        }
    }
    t
}

/// Per-call scratch (Java's `Workspace`).
struct Workspace {
    acc: Vec<f32>,
    max: Vec<f32>,
    z: Vec<f32>,
    h: Vec<f32>,
    count: Vec<usize>,
    non_text: Vec<isize>,
    prev_start: Vec<isize>,
    seen: Vec<u64>,
    seen_byte: [bool; 256],
    scored: usize,
}

fn bucket(v: u64, n: usize, bits: u32) -> usize {
    if n == 1 || (n == 2 && bits >= 16) {
        return v as usize;
    }
    (v.wrapping_add(n as u64 * 0x1000_0000_0000)
        .wrapping_mul(GOLD)
        >> (64 - bits)) as usize
}

/// Bytes `p[s, s + n)`, first byte lowest.
fn window(p: &[u8], s: usize, n: usize) -> u64 {
    let mut v = 0u64;
    for k in 0..n {
        v |= (p[s + k] as u64) << (8 * k);
    }
    v
}

impl HashedNgramModel {
    /// `new HashedNgramModel(in)`: an `InvalidData` or `UnexpectedEof`
    /// error for a bad or cut-off model (Java: `IOException`).
    pub fn read(input: &mut dyn Read) -> io::Result<HashedNgramModel> {
        let mut input = io::BufReader::new(input);
        let mut d = Data(&mut input);
        let magic = d.int()?;
        if magic != MAGIC_HNG2 {
            return Err(bad(format!(
                "Bad magic 0x{magic:08X}, expected 0x{MAGIC_HNG2:08X} (HNG2)"
            )));
        }
        let nc = checked(d.int()?, 1, MAX_CLASSES, "classes")? as usize;
        let mut labels = Vec::with_capacity(nc);
        for _ in 0..nc {
            labels.push(d.utf()?);
        }
        let n_orders = checked(d.int()?, 0, 8, "orders")? as usize;
        // orders and column channels share one feature layout:
        // [orders..., columns...]
        let mut order = Vec::with_capacity(n_orders);
        let mut bits = Vec::new();
        let mut dim = Vec::new();
        let mut row_scale = Vec::new();
        let mut emb = Vec::new();
        let mut mx = 0usize;
        for o in 0..n_orders {
            let n = checked(d.int()?, 1, MAX_ORDER, "order")? as usize;
            let bt = checked(d.int()?, 1, MAX_BITS, "bits")? as u32;
            let dm = checked(d.int()?, 1, MAX_DIM, "dim")? as usize;
            if o > 0 && n < order[o - 1] {
                return Err(bad("orders must be ascending".into()));
            }
            mx = mx.max(n);
            let rows = 1usize << bt;
            row_scale.push(d.floats(rows)?);
            emb.push(d.emb(rows * dm)?);
            order.push(n);
            bits.push(bt);
            dim.push(dm);
        }
        let n_cols = checked(d.int()?, 0, 8, "column channels")? as usize;
        let mut col_kind = Vec::with_capacity(n_cols);
        for _ in 0..n_cols {
            col_kind.push(checked(d.int()?, 0, 1, "column kind")? as usize);
            let bt = checked(d.int()?, 8, 8, "column bits")? as u32;
            let dm = checked(d.int()?, 1, MAX_DIM, "dim")? as usize;
            let rows = 1usize << bt;
            row_scale.push(d.floats(rows)?);
            emb.push(d.emb(rows * dm)?);
            bits.push(bt);
            dim.push(dm);
        }
        let mut base = Vec::with_capacity(dim.len());
        let mut off = 0;
        for &dm in &dim {
            base.push(off);
            off += dm;
        }
        let colwin = checked(d.int()?, 0, 1 << 20, "column window")? as usize;
        let ascii_orders = checked(d.int()?, 0, 8, "ascii orders")? as usize;
        let count_feature = d.int()? != 0;
        let pool = checked(d.int()?, POOL_MEAN, POOL_BOTH, "pool")?;
        let np = if pool == POOL_BOTH { 2 } else { 1 };
        let hidden = checked(d.int()?, 1, MAX_DIM, "hidden")? as usize;
        let width = off;
        let input_dim = np * off + usize::from(count_feature);
        let w1t = transpose(&d.floats(hidden * input_dim)?, hidden, input_dim);
        let b1 = d.floats(hidden)?;
        let w2t = transpose(&d.floats(nc * hidden)?, nc, hidden);
        let b2 = d.floats(nc)?;
        let mut one = [0u8; 1];
        if d.0.read(&mut one)? != 0 {
            return Err(bad("trailing bytes after model".into()));
        }
        let mut seen_base = Vec::with_capacity(bits.len());
        let mut bits_used = 0;
        for &bt in &bits {
            if bt <= MAX_SEEN_BITS {
                seen_base.push(Some(bits_used));
                bits_used += 64usize.max(1 << bt);
            } else {
                seen_base.push(None);
            }
        }
        Ok(HashedNgramModel {
            labels,
            n_orders,
            max_n: mx as isize,
            ascii_orders,
            hidden,
            input_dim,
            width,
            pool,
            np,
            n_cols,
            colwin,
            count_feature,
            order,
            bits,
            dim,
            base,
            col_kind,
            row_scale,
            emb,
            w1t,
            b1,
            w2t,
            b2,
            seen_base,
            seen_words: bits_used / 64,
        })
    }

    /// The model from its bytes.
    pub fn from_bytes(mut bytes: &[u8]) -> io::Result<HashedNgramModel> {
        Self::read(&mut bytes)
    }

    /// `getLabels()`.
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// `getNumClasses()`.
    pub fn num_classes(&self) -> usize {
        self.labels.len()
    }

    fn workspace(&self, from: usize) -> Workspace {
        Workspace {
            acc: vec![0f32; self.width],
            max: vec![f32::NEG_INFINITY; self.width],
            z: vec![0f32; self.input_dim],
            h: vec![0f32; self.hidden],
            count: vec![0; self.n_orders + self.n_cols],
            non_text: vec![0; BLOCK + 2 * MAX_ORDER as usize],
            prev_start: vec![from as isize - 1; self.n_orders],
            seen: vec![0u64; self.seen_words],
            seen_byte: [false; 256],
            scored: 0,
        }
    }

    /// `logits(p, from, to, out)`: raw logits for `p[from, to)` into
    /// `out` (of length [`num_classes`](Self::num_classes)).
    ///
    /// Windows around the first [`CHECKPOINT_NON_TEXT`] non-text bytes are
    /// always scored. If the probe goes on and the logits there already
    /// lead by `EARLY_STOP_MARGIN`, the rest only adds windows around byte
    /// values not seen yet; otherwise it is scored in full.
    ///
    /// `false`, leaving `out` untouched, when the input has no non-text
    /// byte and the model scores only windows holding one (abstain).
    pub fn logits(&self, p: &[u8], from: usize, to: usize, out: &mut [f32]) -> bool {
        self.logits_with_checkpoint(p, from, to, out, CHECKPOINT_NON_TEXT)
    }

    /// As [`logits`](Self::logits) with the early-stop checkpoint given
    /// (Java's package-private overload; `usize::MAX` is
    /// `Integer.MAX_VALUE`, scoring everything).
    pub fn logits_with_checkpoint(
        &self,
        p: &[u8],
        from: usize,
        to: usize,
        out: &mut [f32],
        checkpoint: usize,
    ) -> bool {
        let mut ws = self.workspace(from);
        let i = self.score_non_text(p, from, to, checkpoint, &mut ws);
        let mut non_text = ws.scored;
        if non_text == 0 && self.ascii_orders == 0 {
            return false;
        }
        self.score_columns(p, from, to, &mut ws);
        // with ascii_orders > 0 the checkpoint logits would lack those
        // orders (scored last)
        if i < to && self.ascii_orders == 0 && self.leads_at_checkpoint(&mut ws, non_text, out) {
            non_text += self.score_new_byte_values(p, from, i, to, &mut ws);
        } else if i < to {
            self.score_non_text(p, i, to, usize::MAX, &mut ws);
            non_text = ws.scored;
        }
        for o in 0..self.n_orders {
            if self.order[o] <= self.ascii_orders {
                ws.count[o] = self.score_all_windows(o, p, from, to, &mut ws);
            }
        }
        self.dense(&mut ws, non_text, out);
        true
    }

    fn score_columns(&self, p: &[u8], from: usize, to: usize, ws: &mut Workspace) {
        let end = to.min(from.saturating_add(self.colwin));
        for c in 0..self.n_cols {
            let f = self.n_orders + c;
            let mut n = 0;
            let mut j = from + self.col_kind[c];
            while j < end {
                self.accumulate(f, p[j] as usize, ws);
                n += 1;
                j += 2;
            }
            ws.count[f] = n;
        }
    }

    /// Scores the windows around non-text bytes of `p[i, to)` until
    /// `limit` of them have been scored in all; returns where it stopped.
    fn score_non_text(
        &self,
        p: &[u8],
        mut i: usize,
        to: usize,
        limit: usize,
        ws: &mut Workspace,
    ) -> usize {
        // windows are visited in ascending start order per channel, as a
        // single sliding pass would, so each pooled sum sees the same float
        // additions in the same order
        while i < to && ws.scored < limit {
            let b1 = to.min(i + BLOCK);
            let room = limit - ws.scored;
            let mut k = 0;
            while i < b1 && k < room {
                ws.non_text[k] = i as isize;
                k += NON_TEXT[p[i] as usize];
                i += 1;
            }
            ws.scored += k;
            self.score_non_text_windows_all(p, to, k, ws);
        }
        i
    }

    /// Scores `p[i, to)` only where a byte value first occurs (a sibling
    /// charset often differs in one rare byte, which may first appear
    /// late); returns its non-text byte count.
    fn score_new_byte_values(
        &self,
        p: &[u8],
        from: usize,
        mut i: usize,
        to: usize,
        ws: &mut Workspace,
    ) -> usize {
        ws.seen_byte = [false; 256];
        for &b in &p[from..i] {
            ws.seen_byte[b as usize] = true;
        }
        let mut non_text = 0;
        let mut pushed = i as isize - 1;
        let max_n = self.max_n;
        while i < to {
            let b1 = to.min(i + BLOCK);
            let mut k = 0;
            while i < b1 {
                let b = p[i] as usize;
                non_text += NON_TEXT[b];
                if !ws.seen_byte[b] {
                    ws.seen_byte[b] = true;
                    // a new text byte value counts through the non-text
                    // bytes beside it
                    let is_non_text = NON_TEXT[b] != 0;
                    let ii = i as isize;
                    let lo = (pushed + 1).max(if is_non_text { ii } else { ii - max_n + 1 });
                    let hi = if is_non_text {
                        ii
                    } else {
                        (to as isize - 1).min(ii + max_n - 1)
                    };
                    let mut j = lo;
                    while j <= hi {
                        if NON_TEXT[p[j as usize] as usize] != 0 {
                            ws.non_text[k] = j;
                            k += 1;
                            pushed = j;
                        }
                        j += 1;
                    }
                }
                i += 1;
            }
            self.score_non_text_windows_all(p, to, k, ws);
        }
        non_text
    }

    /// Whether the top class already leads by `EARLY_STOP_MARGIN`; uses
    /// `out` as scratch.
    fn leads_at_checkpoint(&self, ws: &mut Workspace, non_text: usize, out: &mut [f32]) -> bool {
        self.dense(ws, non_text, out);
        let mut top = f32::NEG_INFINITY;
        let mut second = f32::NEG_INFINITY;
        for &x in &out[..self.labels.len()] {
            if x > top {
                second = top;
                top = x;
            } else if x > second {
                second = x;
            }
        }
        top - second >= EARLY_STOP_MARGIN
    }

    /// Pools the channels and runs the dense layers into `out`.
    fn dense(&self, ws: &mut Workspace, non_text: usize, out: &mut [f32]) {
        ws.z.fill(0.0);
        for f in 0..self.n_orders + self.n_cols {
            if ws.count[f] == 0 {
                continue;
            }
            let dm = self.dim[f];
            let b0 = self.base[f];
            let inv = 1f32 / ws.count[f] as f32;
            let zo = self.np * b0;
            for j in 0..dm {
                if self.pool != POOL_MAX {
                    ws.z[zo + j] = ws.acc[b0 + j] * inv;
                }
                if self.pool != POOL_MEAN {
                    let at = zo + if self.pool == POOL_BOTH { dm } else { 0 } + j;
                    ws.z[at] = ws.max[b0 + j];
                }
            }
        }
        if self.count_feature {
            ws.z[self.input_dim - 1] = ((non_text as f64).ln_1p() / 4.0) as f32;
        }
        // the dense layers loop over the output unit innermost; each unit
        // still sums its inputs in index order
        let hidden = self.hidden;
        ws.h.copy_from_slice(&self.b1);
        for j in 0..self.input_dim {
            let zj = ws.z[j];
            let w = &self.w1t[j * hidden..][..hidden];
            for (h, &w) in ws.h.iter_mut().zip(w) {
                *h += w * zj;
            }
        }
        for h in ws.h.iter_mut() {
            *h = if *h > 0.0 { *h } else { 0.0 };
        }
        let nc = self.labels.len();
        out[..nc].copy_from_slice(&self.b2);
        for j in 0..hidden {
            let hj = ws.h[j];
            let w = &self.w2t[j * nc..][..nc];
            for (o, &w) in out[..nc].iter_mut().zip(w) {
                *o += w * hj;
            }
        }
    }

    fn score_non_text_windows_all(&self, p: &[u8], to: usize, k: usize, ws: &mut Workspace) {
        for o in 0..self.n_orders {
            if self.order[o] > self.ascii_orders {
                let n = self.score_non_text_windows(o, p, to, k, ws);
                ws.count[o] += n;
            }
        }
    }

    /// Scores each not-yet-scored order-`o` window holding one of
    /// `ws.non_text[0, k)`.
    fn score_non_text_windows(
        &self,
        o: usize,
        p: &[u8],
        to: usize,
        k: usize,
        ws: &mut Workspace,
    ) -> usize {
        let n = self.order[o];
        let bt = self.bits[o];
        let mut last = ws.prev_start[o];
        let mut scored = 0;
        for t in 0..k {
            let q = ws.non_text[t];
            let s1 = q.min(to as isize - n as isize);
            let mut s = (last + 1).max(q - n as isize + 1);
            while s <= s1 {
                let row = bucket(window(p, s as usize, n), n, bt);
                self.accumulate(o, row, ws);
                scored += 1;
                last = s;
                s += 1;
            }
        }
        ws.prev_start[o] = last;
        scored
    }

    fn score_all_windows(
        &self,
        o: usize,
        p: &[u8],
        from: usize,
        to: usize,
        ws: &mut Workspace,
    ) -> usize {
        let n = self.order[o];
        let bt = self.bits[o];
        let mut scored = 0;
        let mut s = from;
        while s + n <= to {
            let row = bucket(window(p, s, n), n, bt);
            self.accumulate(o, row, ws);
            scored += 1;
            s += 1;
        }
        scored
    }

    /// Adds channel `f`'s embedding row `row` to its sum and max. A row
    /// already seen cannot raise the max, so tracked channels skip it
    /// there; the sum still takes every row in order.
    fn accumulate(&self, f: usize, row: usize, ws: &mut Workspace) {
        let s = self.row_scale[f][row];
        let dm = self.dim[f];
        let e = &self.emb[f][row * dm..][..dm];
        let ob = self.base[f];
        let acc = &mut ws.acc[ob..][..dm];
        if let Some(sb) = self.seen_base[f] {
            let bit = sb + row;
            let m = 1u64 << (bit & 63);
            if ws.seen[bit >> 6] & m != 0 {
                for (a, &e) in acc.iter_mut().zip(e) {
                    *a += s * e as f32;
                }
                return;
            }
            ws.seen[bit >> 6] |= m;
        }
        let mx = &mut ws.max[ob..][..dm];
        for ((a, m), &e) in acc.iter_mut().zip(mx.iter_mut()).zip(e) {
            let x = s * e as f32;
            *a += x;
            if x > *m {
                *m = x;
            }
        }
    }
}
