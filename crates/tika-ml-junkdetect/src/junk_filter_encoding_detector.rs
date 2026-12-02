// SPDX-License-Identifier: Apache-2.0

//! Port of `JunkFilterEncodingDetector`: a meta encoding detector that
//! arbitrates the charset candidates of the composite chain by which decode
//! of the probe reads as real text.
//!
//! It reads the probe, keeps the declared and structural anchors plus the
//! strongest statistical candidates, and decodes and cleans
//! ([`html_content_cleaner::clean`]) each. Two rules decide without a model:
//! a declared charset whose decode equals another candidate's wins (unless
//! a structural proof contradicts it), and identical decodes abstain.
//! Otherwise [`hashed_arbitration`] decides with the bundled
//! [`HashedJunkModel`]. Without a model the filter is a no-op.

use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::{Arc, LazyLock};

use indexmap::IndexMap;
use tika_core::detect::charset_supersets::{decode_as, jdk_decode_as};
use tika_core::detect::{
    BomDetector, EncodingDetector, EncodingDetectorContext, EncodingResult, ResultType,
};
use tika_core::io::TikaInputStream;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;
use tika_encoding_detector_mojibuster::adaptive_probe::DEFAULT_RAW_CAP;
use tika_encoding_detector_mojibuster::evidence_probe;
use tika_encoding_detector_mojibuster::structural_encoding_rules::has_wide_utf8_sequence;

use crate::hashed_arbitration;
use crate::hashed_junk_model::HashedJunkModel;
use crate::html_content_cleaner;
use crate::junk_detector::JunkDetector;

/// How many probe bytes to read (the charset base detectors' default).
const DEFAULT_READ_LIMIT: usize = 16384;
/// The band keeps the top statistical candidates ...
const ALWAYS_KEEP_TOP_N: usize = 2;
/// ... and any deeper one at least this confident.
const MIN_TAIL_CONFIDENCE: f32 = 0.5;

const BOM_DETECTOR: &str = "BOMDetector";

static LEGACY_FREQUENCY: LazyLock<HashMap<String, i64>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    for line in include_str!("legacy-charset-frequency.txt").split('\n') {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut f = line.split('\t');
        let name = f.next().expect("name");
        let count = f.next().expect("count").trim().parse().expect("count");
        m.insert(name.to_string(), count);
    }
    m
});

/// `JunkFilterEncodingDetector`.
#[derive(Debug, Clone)]
pub struct JunkFilterEncodingDetector {
    /// `None` when the bundled model failed to load: a no-op.
    model: Option<Arc<HashedJunkModel>>,
    read_limit: usize,
}

impl Default for JunkFilterEncodingDetector {
    /// The bundled model; a load failure is logged and leaves the filter a
    /// no-op rather than failing detection.
    fn default() -> Self {
        let model = match JunkDetector::load_from_classpath() {
            Ok(d) => Some(Arc::clone(d.get_model())),
            Err(e) => {
                log::warn!(
                    "Failed to load the junk model; JunkFilterEncodingDetector will operate as a no-op: {e}"
                );
                None
            }
        };
        Self::with_model(model)
    }
}

impl JunkFilterEncodingDetector {
    /// `new JunkFilterEncodingDetector()`: the bundled model.
    pub fn new() -> Self {
        Self::default()
    }

    /// `new JunkFilterEncodingDetector(model)`: `None` gives a no-op filter
    /// whose [`candidates`](Self::candidates) still works.
    pub fn with_model(model: Option<Arc<HashedJunkModel>>) -> Self {
        JunkFilterEncodingDetector {
            model,
            read_limit: DEFAULT_READ_LIMIT,
        }
    }

    pub fn get_read_limit(&self) -> usize {
        self.read_limit
    }

    pub fn set_read_limit(&mut self, read_limit: usize) {
        self.read_limit = read_limit;
    }

    /// `candidates(tis, context)`: what this filter arbitrates for `tis`,
    /// for trainers and diagnostics; `None` without a stream or for an
    /// empty probe.
    pub fn candidates(
        &self,
        tis: Option<&mut TikaInputStream>,
        context: &mut EncodingDetectorContext,
    ) -> io::Result<Option<Candidates>> {
        let Some(tis) = tis else {
            return Ok(None);
        };
        let bytes = self.read_probe(tis, context)?;
        Ok(bytes.map(|b| prepare(strip_bom_bytes(&b), context)))
    }

    /// `readProbe`: EvidenceProbe's probe, the kind Mojibuster reads, through
    /// the context's cache; `None` when empty.
    fn read_probe(
        &self,
        tis: &mut TikaInputStream,
        context: &mut EncodingDetectorContext,
    ) -> io::Result<Option<Arc<Vec<u8>>>> {
        let (ct, rc) = (self.read_limit as i32, DEFAULT_RAW_CAP as i32);
        let probe = match context
            .get_probe_cache()
            .get_kind(evidence_probe::KIND, ct, rc)
        {
            Some(cached) => cached,
            None => {
                let probe = Arc::new(evidence_probe::read(tis, self.read_limit, DEFAULT_RAW_CAP)?);
                context.get_probe_cache_mut().put_kind(
                    Arc::clone(&probe),
                    evidence_probe::KIND,
                    ct,
                    rc,
                );
                probe
            }
        };
        Ok(if probe.is_empty() { None } else { Some(probe) })
    }

    fn detect_in(
        &self,
        model: &HashedJunkModel,
        tis: Option<&mut TikaInputStream>,
        context: &mut EncodingDetectorContext,
    ) -> io::Result<Vec<EncodingResult>> {
        if context.get_results().is_empty() || context.get_unique_charsets().len() <= 1 {
            // nothing to arbitrate: the composite's default ordering picks
            return Ok(Vec::new());
        }
        let Some(tis) = tis else {
            context.set_arbitration_info(Some("junk-filter-no-stream".into()));
            return Ok(Vec::new());
        };
        let Some(probe) = self.read_probe(tis, context)? else {
            context.set_arbitration_info(Some("junk-filter-empty-stream".into()));
            return Ok(Vec::new());
        };
        let bytes = strip_bom_bytes(&probe);
        let prepared = prepare(bytes, context);
        match prepared.rule {
            Rule::TooFewTexts => {
                log::trace!("junk-filter <=1 usable candidate, abstaining");
                return Ok(Vec::new());
            }
            Rule::PreferStructural => {
                let cs = prepared.rule_charset.expect("rule charset");
                context.set_arbitration_info(Some("junk-filter-prefer-structural".into()));
                return Ok(vec![EncodingResult::new(
                    cs,
                    context.get_top_confidence_for(cs),
                )]);
            }
            Rule::PreferDeclarative => {
                context.set_arbitration_info(Some("junk-filter-prefer-declarative".into()));
                return Ok(result(
                    prepared.rule_charset.expect("rule charset"),
                    bytes,
                    context,
                ));
            }
            Rule::IdenticalDecodings => {
                // text cannot tell them apart: a validated BOM, else the
                // legacy-page frequency prior, else the default ordering
                if let Some(bom) = bom_hinted(context, &prepared.texts) {
                    context
                        .set_arbitration_info(Some("junk-filter-identical-decodings-bom".into()));
                    return Ok(vec![EncodingResult::new(
                        bom,
                        context.get_top_confidence_for(bom),
                    )]);
                }
                if let Some(frequent) = most_frequent_legacy(prepared.texts.keys().copied()) {
                    context.set_arbitration_info(Some(
                        "junk-filter-identical-decodings-frequency".into(),
                    ));
                    return Ok(vec![EncodingResult::new(
                        frequent,
                        context.get_top_confidence_for(frequent),
                    )]);
                }
                context.set_arbitration_info(Some("junk-filter-identical-decodings".into()));
                return Ok(Vec::new());
            }
            Rule::Model => {}
        }
        let decision = hashed_arbitration::decide_candidates(model, &prepared);
        let pick = decision.pick();
        let deferred = pick != decision.get_champion();
        context.set_arbitration_info(Some(
            if deferred {
                "junk-filter-hashed-deferred"
            } else {
                "junk-filter-hashed"
            }
            .into(),
        ));
        log::trace!(
            "junk-filter -> {} (champion {}, margin {}, anchor {:?})",
            pick.name(),
            decision.get_champion().name(),
            decision.get_logit(),
            decision.get_anchor().map(|a| a.name())
        );
        Ok(result(pick, bytes, context))
    }
}

impl EncodingDetector for JunkFilterEncodingDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        let Some(model) = &self.model else {
            return Ok(Vec::new());
        };
        let Some(shared) = EncodingDetectorContext::from_parse_context(context) else {
            return Ok(Vec::new());
        };
        let mut ctx = shared.lock().expect("encoding detector context");
        self.detect_in(model, tis, &mut ctx)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.ml.junkdetect.JunkFilterEncodingDetector"
    }

    fn is_meta(&self) -> bool {
        true
    }
}

/// `pick`, or its windows-125x sibling when the probe's C1 bytes prove it.
fn result(
    pick: Charset,
    bytes: &[u8],
    context: &mut EncodingDetectorContext,
) -> Vec<EncodingResult> {
    let confidence = context.get_top_confidence_for(pick);
    if let Some(sibling) = windows_sibling(pick, bytes) {
        // Java concatenates, so a missing info reads "null-c1-sibling"
        let info = format!(
            "{}-c1-sibling",
            context.get_arbitration_info().unwrap_or("null")
        );
        context.set_arbitration_info(Some(info));
        return vec![EncodingResult::new(sibling, confidence)];
    }
    vec![EncodingResult::new(pick, confidence)]
}

fn windows_sibling_name(iso: &str) -> Option<&'static str> {
    Some(match iso {
        "ISO-8859-1" | "ISO-8859-15" => "windows-1252",
        "ISO-8859-2" => "windows-1250",
        "ISO-8859-7" => "windows-1253",
        "ISO-8859-8" => "windows-1255",
        "ISO-8859-9" => "windows-1254",
        "ISO-8859-13" => "windows-1257",
        _ => return None,
    })
}

/// `windowsSibling(pick, bytes)`: the windows-125x sibling of an ISO-8859
/// `pick` when the two cleaned decodes differ only where the ISO side has a
/// C1 control the sibling prints (punctuation typed in windows-125x); a
/// letter difference means the text decides. Lengths and positions are in
/// UTF-16 units, as in Java.
pub fn windows_sibling(pick: Charset, bytes: &[u8]) -> Option<Charset> {
    let name = windows_sibling_name(pick.name())?;
    if !has_c1_evidence(bytes) {
        return None;
    }
    let windows = Charset::for_name(name).ok()?;
    let iso: Vec<u16> = html_content_cleaner::clean(&pick.decode(bytes)?)
        .encode_utf16()
        .collect();
    let win: Vec<u16> = html_content_cleaner::clean(&windows.decode(bytes)?)
        .encode_utf16()
        .collect();
    if iso.len() != win.len() {
        return None;
    }
    let mut differs = false;
    for (&a, &b) in iso.iter().zip(&win) {
        if a == b {
            continue;
        }
        // Character.isISOControl(b)
        let b_control = b <= 0x1F || (0x7F..=0x9F).contains(&b);
        if !(0x80..=0x9F).contains(&a) || b == 0xFFFD || b_control {
            return None;
        }
        differs = true;
    }
    differs.then_some(windows)
}

/// A 0x80-0x9F byte that follows an ASCII byte (or starts the probe); after
/// a high byte it is likely a UTF-8 continuation.
fn has_c1_evidence(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .enumerate()
        .any(|(i, &v)| (0x80..=0x9F).contains(&v) && (i == 0 || bytes[i - 1] < 0x80))
}

fn is_cjk_charset(name: &str) -> bool {
    let n = name.to_lowercase();
    ["gb", "big5", "euc", "shift", "jis", "2022", "949"]
        .iter()
        .any(|s| n.contains(s))
}

/// `Candidates.Rule`: what decides the charset for the candidates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// The quality model arbitrates.
    Model,
    /// At most one candidate decoded to usable text: the filter abstains.
    TooFewTexts,
    /// A declared charset decodes like another candidate: it wins.
    PreferDeclarative,
    /// As `PreferDeclarative`, but a structural proof contradicts the
    /// declaration.
    PreferStructural,
    /// Every candidate decodes to the same text and none is declared.
    IdenticalDecodings,
}

/// `JunkFilterEncodingDetector.Candidates`: the junk filter's view of one
/// probe.
#[derive(Debug, Clone)]
pub struct Candidates {
    probe: Vec<u8>,
    band: Vec<Charset>,
    texts: IndexMap<Charset, String>,
    structural: Option<Charset>,
    declared: Option<Charset>,
    rule: Rule,
    rule_charset: Option<Charset>,
}

impl Candidates {
    /// The probe bytes the decodes come from, after any byte-order mark.
    pub fn get_probe(&self) -> &[u8] {
        &self.probe
    }

    /// Every charset the band keeps, including those that failed to decode.
    pub fn get_band_charsets(&self) -> &[Charset] {
        &self.band
    }

    /// Cleaned decode of each band charset that produced text, in band
    /// order.
    pub fn get_texts(&self) -> &IndexMap<Charset, String> {
        &self.texts
    }

    /// First STRUCTURAL result with a decode.
    pub fn get_structural(&self) -> Option<Charset> {
        self.structural
    }

    /// First DECLARATIVE result with a decode.
    pub fn get_declared(&self) -> Option<Charset> {
        self.declared
    }

    pub fn get_rule(&self) -> Rule {
        self.rule
    }

    /// The charset a `Prefer*` rule picks.
    pub fn get_rule_charset(&self) -> Option<Charset> {
        self.rule_charset
    }
}

fn prepare(bytes: &[u8], context: &EncodingDetectorContext) -> Candidates {
    // decode, then clean as the trainer does; charsets that decode the raw
    // probe identically share one clean
    let mut texts: IndexMap<Charset, String> = IndexMap::new();
    let mut cleaned_by_raw: HashMap<String, String> = HashMap::new();
    let band = band_filter(context, &context.get_unique_charsets());
    for &cs in &band {
        let Some(raw) = safe_decode(bytes, cs).filter(|r| !r.is_empty()) else {
            log::trace!("junk-filter decode {} -> null/empty", cs.name());
            continue;
        };
        let decoded = cleaned_by_raw
            .entry(raw)
            .or_insert_with_key(|raw| html_content_cleaner::clean(raw))
            .clone();
        if !decoded.is_empty() {
            texts.insert(cs, decoded);
        }
    }
    let structural = first_anchor(context, &texts, ResultType::Structural);
    let declared_anchor = first_anchor(context, &texts, ResultType::Declarative);
    let mut rule = Rule::Model;
    let mut rule_charset = None;
    if texts.len() <= 1 {
        rule = Rule::TooFewTexts;
    } else if let Some(declared) = pick_declarative_with_equivalent_decode(context, &texts) {
        // a structural proof outranks a declaration it contradicts (the
        // equivalent-decode shortcut compares tag-stripped text, so high
        // bytes in markup alone tie)
        match conflicting_structural(context, &texts, declared) {
            Some(proof) if overrides_declared(proof, declared, bytes) => {
                rule = Rule::PreferStructural;
                rule_charset = Some(proof);
            }
            _ => {
                rule = Rule::PreferDeclarative;
                rule_charset = Some(declared);
            }
        }
    } else if all_decodings_identical(&texts) {
        rule = Rule::IdenticalDecodings;
    }
    Candidates {
        probe: bytes.to_vec(),
        band,
        texts,
        structural,
        declared: declared_anchor,
        rule,
        rule_charset,
    }
}

/// The results of every detector, in detector order.
fn all_results(context: &EncodingDetectorContext) -> impl Iterator<Item = &EncodingResult> {
    context
        .get_results()
        .iter()
        .flat_map(|r| r.get_encoding_results())
}

/// First result of `ty`, in detector order, whose charset decoded.
fn first_anchor(
    context: &EncodingDetectorContext,
    texts: &IndexMap<Charset, String>,
    ty: ResultType,
) -> Option<Charset> {
    all_results(context)
        .find(|er| er.get_result_type() == ty && texts.contains_key(&er.get_charset()))
        .map(EncodingResult::get_charset)
}

/// `bandFilter`: every declarative and structural anchor, the top
/// [`ALWAYS_KEEP_TOP_N`] statistical candidates by confidence, and any
/// deeper one at least [`MIN_TAIL_CONFIDENCE`] confident; in `all`'s order.
fn band_filter(context: &EncodingDetectorContext, all: &[Charset]) -> Vec<Charset> {
    let mut anchors = HashSet::new();
    let mut stats = Vec::new();
    for er in all_results(context) {
        match er.get_result_type() {
            ResultType::Declarative | ResultType::Structural => {
                anchors.insert(er.get_charset());
            }
            ResultType::Statistical => stats.push(er),
        }
    }
    // stable, like List.sort
    stats.sort_by(|a, b| b.get_confidence().total_cmp(&a.get_confidence()));
    let keep_stat: HashSet<Charset> = stats
        .iter()
        .enumerate()
        .filter(|(i, er)| *i < ALWAYS_KEEP_TOP_N || er.get_confidence() >= MIN_TAIL_CONFIDENCE)
        .map(|(_, er)| er.get_charset())
        .collect();
    all.iter()
        .copied()
        .filter(|cs| anchors.contains(cs) || keep_stat.contains(cs))
        .collect()
}

/// The first DECLARATIVE charset whose decode equals another candidate's.
fn pick_declarative_with_equivalent_decode(
    context: &EncodingDetectorContext,
    candidates: &IndexMap<Charset, String>,
) -> Option<Charset> {
    all_results(context)
        .filter(|er| er.get_result_type() == ResultType::Declarative)
        .find_map(|er| {
            let cs = er.get_charset();
            let decoded = candidates.get(&cs)?;
            candidates
                .iter()
                .any(|(&other, t)| other != cs && t == decoded)
                .then_some(cs)
        })
}

/// A decoded STRUCTURAL candidate other than the declared charset.
fn conflicting_structural(
    context: &EncodingDetectorContext,
    candidates: &IndexMap<Charset, String>,
    declared: Charset,
) -> Option<Charset> {
    all_results(context)
        .filter(|er| er.get_result_type() == ResultType::Structural)
        .map(EncodingResult::get_charset)
        .find(|&cs| cs != declared && candidates.contains_key(&cs))
}

/// UTF-8 against a variable-length CJK declaration needs a wide sequence
/// (a 2-byte CJK pair can fake a 2-byte UTF-8 char); other proofs win.
fn overrides_declared(structural: Charset, declared: Charset, bytes: &[u8]) -> bool {
    if structural.name() == "UTF-8" && is_cjk_charset(declared.name()) {
        return has_wide_utf8_sequence(bytes);
    }
    true
}

fn all_decodings_identical(candidates: &IndexMap<Charset, String>) -> bool {
    let mut values = candidates.values();
    let Some(first) = values.next() else {
        return true;
    };
    values.all(|s| s == first)
}

/// `safeDecode`: CJK candidates decode on their vendor superset; `None`
/// when no decoder is ported (Java's catch-all).
fn safe_decode(bytes: &[u8], charset: Charset) -> Option<String> {
    decode_as(charset).decode(bytes)
}

fn strip_bom_bytes(bytes: &[u8]) -> &[u8] {
    &bytes[BomDetector::bom_length(bytes)..]
}

/// The candidate `BOMDetector` reported, if it survived decoding.
fn bom_hinted(
    context: &EncodingDetectorContext,
    candidates: &IndexMap<Charset, String>,
) -> Option<Charset> {
    context
        .get_results()
        .iter()
        .find(|r| {
            r.get_detector_name() == BOM_DETECTOR && candidates.contains_key(&r.get_charset())
        })
        .map(|r| r.get_charset())
}

/// `mostFrequentLegacy`: among identically decoding candidates, the most
/// frequent on legacy-charset pages; `None` when a Unicode charset is among
/// them or nothing is more frequent than the rest.
fn most_frequent_legacy(candidates: impl IntoIterator<Item = Charset>) -> Option<Charset> {
    let mut best = None;
    let mut best_count = 0i64;
    let mut tie = false;
    for cs in candidates {
        if cs.name().starts_with("UTF-") || cs.name() == "US-ASCII" {
            return None;
        }
        let count = LEGACY_FREQUENCY
            .get(cs.name())
            .or_else(|| LEGACY_FREQUENCY.get(jdk_decode_as(cs).name()))
            .copied()
            .unwrap_or(0);
        if count > best_count {
            best = Some(cs);
            best_count = count;
            tie = false;
        } else if count == best_count {
            tie = true;
        }
    }
    if tie { None } else { best }
}

/// `expandHtmlEntities(s)`: the historical entry point; delegates to
/// [`html_content_cleaner::expand_html_entities`].
pub fn expand_html_entities(s: &str) -> String {
    html_content_cleaner::expand_html_entities(s)
}
