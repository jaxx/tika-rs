// SPDX-License-Identifier: Apache-2.0

//! Port of `MojibusterEncodingDetector`: the charset detection pipeline.
//! Structural checks for UTF-32, UTF-8 and ISO-2022 come first, then the
//! hashed byte n-gram model ([`HashedNgramEncodingDetector`]) for
//! everything else, UTF-16 and UTF-32 included.
//!
//! In order:
//! 1. **Pure ASCII** (no NUL, no byte from 0x80 up, no C0 control other
//!    than TAB, LF, FF, CR, ESC): ISO-2022 if its escapes decode to CJK,
//!    else the windows-1252 fallback.
//! 2. **UTF-32 code point validity** ([`wide_unicode_detector`]): a
//!    STRUCTURAL candidate.
//! 3. **UTF-8 grammar**: a STRUCTURAL candidate when the probe is UTF-8;
//!    vetoes the model's UTF-8 when it cannot be.
//! 4. **The n-gram model** on the HTML-stripped probe: STATISTICAL
//!    candidates, UTF-16 vetoed under an endianness whose surrogates are
//!    broken.
//!
//! A BOM is not handled here: `BOMDetector` runs first in the chain. Its
//! bytes are dropped before the model.

use std::io;
use std::sync::Arc;

use tika_core::detect::high_byte_letter_stats::{count_cased_high_byte_letters, count_high_bytes};
use tika_core::detect::{
    BomDetector, EncodingDetector, EncodingDetectorContext, EncodingResult, ResultType,
};
use tika_core::io::TikaInputStream;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::parser::ParseContext;

use crate::adaptive_probe::{DEFAULT_CONTENT_TARGET, DEFAULT_RAW_CAP};
use crate::charset_confusables::WESTERN_LATIN_FAMILY;
use crate::decode_equivalence::byte_identical_on_probe;
use crate::hashed_ngram_encoding_detector::HashedNgramEncodingDetector;
use crate::structural_encoding_rules::{self as rules, Utf8Result};
use crate::{cjk_decode_validator, evidence_probe, html_byte_stripper, wide_unicode_detector};

/// The probe: sized by tag-stripped content (16 KB), at most 512 KB raw;
/// `EvidenceProbe` adds windows from past it when it is not decisive.
const PROBE_CONTENT_TARGET: usize = DEFAULT_CONTENT_TARGET;
const PROBE_RAW_CAP: usize = DEFAULT_RAW_CAP;

/// Well-formed tags (comments included) before the stripped probe is
/// trusted: stray `0x3C` bytes (EBCDIC, plain text) rarely form one.
const MIN_TAG_COUNT_TO_USE_STRIP: usize = 1;

/// Entities that make a tagless probe markup enough to strip.
const MIN_ENTITY_COUNT_TO_USE_STRIP: usize = 3;

/// A UTF-32 STRUCTURAL candidate's confidence.
const UTF32_STRUCTURAL_CONF: f32 = 0.95;

/// A UTF-8 STRUCTURAL candidate's confidence: high but below 1.0, as short
/// CJK probes can pass the grammar by chance.
const UTF8_STRUCTURAL_CONF: f32 = 0.95;

/// An ISO-2022-JP/KR/CN STRUCTURAL candidate's confidence.
const ISO2022_STRUCTURAL_CONF: f32 = 0.95;

/// ISO-2022 decode-verify: real CJK at a near-zero replacement rate, so a
/// stray `ESC $` in ASCII does not win.
const ISO2022_MIN_CJK: usize = 4;
const ISO2022_MAX_FFFD_RATE: f64 = 0.05;

/// False-CJK veto: a legacy-CJK model candidate whose UTF-8-stripped decode
/// fails at this rate or more is dropped.
const CJK_FAILURE_VETO_THRESHOLD: f64 = 0.025;

/// The windows-1252 fallback's confidence: "I don't know".
const FALLBACK_CONFIDENCE: f32 = 0.1;

/// The windows-1252 alternative added behind a lone statistical UTF-16/32
/// pick (JunkFilter's tail band).
const LONE_WIDE_ALTERNATIVE_CONF: f32 = 0.5;

/// Malformed UTF-8 tolerated per byte on long probes before the model's
/// UTF-8 pick is dropped (TACTICAL in Java).
const UTF8_MALFORMED_TOLERANCE: f64 = 0.0001;

/// The floor of tolerated UTF-8 errors, for short probes.
const UTF8_MAX_TOLERATED_ERRORS: usize = 1;

/// Valid multi-byte sequences before a tolerated probe is promoted to
/// STRUCTURAL.
const MIN_TOLERATED_UTF8_SEQUENCES: usize = 30;

/// Long probes: errors tolerated per valid multi-byte sequence (literal
/// U+FFFD not counted as evidence).
const UTF8_ERRORS_PER_SEQUENCE: f64 = 0.10;

/// The WHATWG default for unlabeled Western content.
const WIN1252: &str = "windows-1252";

fn win1252() -> Charset {
    Charset::for_name(WIN1252).expect("windows-1252")
}

/// `MojibusterEncodingDetector` (`mojibuster-encoding-detector`).
#[derive(Debug)]
pub struct MojibusterEncodingDetector {
    model: HashedNgramEncodingDetector,
}

impl MojibusterEncodingDetector {
    /// `new MojibusterEncodingDetector()`: over the bundled model.
    pub fn new() -> io::Result<Self> {
        Ok(MojibusterEncodingDetector {
            model: HashedNgramEncodingDetector::new()?,
        })
    }

    /// `detect(byte[])`: no metadata.
    pub fn detect_bytes(&self, probe: &[u8]) -> Vec<EncodingResult> {
        self.detect_probe(Some(probe), None)
    }

    /// `detect(byte[], Metadata)`: a `None` probe is Java's `null`. Unless
    /// the metadata's content type is neither HTML nor XML, HTML is
    /// stripped before the model (never before the wide-Unicode checks,
    /// which need the bytes aligned).
    pub fn detect_probe(
        &self,
        probe: Option<&[u8]>,
        metadata: Option<&Metadata>,
    ) -> Vec<EncodingResult> {
        // The BOM is BOMDetector's; here its bytes are noise. The
        // wide-Unicode checks still see it.
        let with_bom = probe;
        let probe = probe.map(|p| &p[BomDetector::bom_length(p)..]);
        log::trace!(
            "mojibuster enter probe={}B highBytes={}",
            probe.map_or(0, <[u8]>::len),
            count_high_bytes(probe)
        );
        // never an empty list: it would fail the whole detection
        let Some(probe) = probe.filter(|p| p.len() >= 2) else {
            log::trace!("mojibuster -> windows-1252 fallback (probe<2B)");
            return windows1252_fallback();
        };
        let with_bom = with_bom.unwrap_or(probe);

        // ISO-2022 is 7-bit and escape-based
        let ascii_range = is_ascii_range(probe);
        if ascii_range && let Some(iso2022) = detect_iso2022_verified(probe) {
            log::trace!("mojibuster -> {} (iso-2022 structural)", iso2022.name());
            return vec![EncodingResult::with_type(
                iso2022,
                ISO2022_STRUCTURAL_CONF,
                Some(iso2022.name()),
                ResultType::Structural,
            )];
        }
        // Pure ASCII decodes the same under every ASCII-compatible charset
        if is_pure_ascii(probe) {
            log::trace!("mojibuster -> windows-1252 fallback (pure ASCII)");
            return windows1252_fallback();
        }

        let mut pool = Vec::new();

        // UTF-32 validity, and UTF-16/UTF-32 validity for the model's picks
        let wide = wide_unicode_detector::analyze(with_bom);
        log::trace!("mojibuster wideUnicode {wide:?}");
        if let Some(cs) = wide.charset {
            pool.push(EncodingResult::with_type(
                cs,
                UTF32_STRUCTURAL_CONF,
                Some(cs.name()),
                ResultType::Structural,
            ));
        }

        // The UTF-8 grammar: NOT_UTF8 drops the model's UTF-8 (unless the
        // errors are few enough to be corruption), LIKELY_UTF8 adds a
        // STRUCTURAL candidate, AMBIGUOUS leaves it to the model.
        let utf8_stats = rules::utf8_stats(probe);
        let utf8 = utf8_stats.to_result();
        let mut utf8_tolerated = false;
        if utf8 == Utf8Result::NotUtf8 {
            let errors = utf8_stats.errors();
            // an absolute floor for short probes, a rate for long ones;
            // Java's (int) cast truncates
            let max_tolerated = UTF8_MAX_TOLERATED_ERRORS
                .max((probe.len() as f64 * UTF8_MALFORMED_TOLERANCE) as usize);
            let evidence = utf8_stats.sequences() as i64 - count_replacement_chars(probe) as i64;
            let per_sequence = evidence >= MIN_TOLERATED_UTF8_SEQUENCES as i64
                && errors as f64 <= evidence as f64 * UTF8_ERRORS_PER_SEQUENCE;
            if errors > 0 && (errors <= max_tolerated || per_sequence) {
                utf8_tolerated = true;
            }
            if errors > 0 {
                log::trace!(
                    "mojibuster utf8 NOT_UTF8 {}tolerated: {errors} error events in {}B",
                    if utf8_tolerated { "" } else { "NOT " },
                    probe.len()
                );
            }
        }
        log::trace!("mojibuster utf8Check={utf8} tolerated={utf8_tolerated}");
        // Tolerance alone does not promote a short probe (a zip entry name
        // with one coincidental error); abundant evidence does (TIKA-4810).
        let evidence_tolerated =
            utf8_tolerated && utf8_stats.sequences() >= MIN_TOLERATED_UTF8_SEQUENCES;
        if utf8 == Utf8Result::LikelyUtf8 || evidence_tolerated {
            pool.push(EncodingResult::with_type(
                Charset::for_name("UTF-8").expect("UTF-8"),
                UTF8_STRUCTURAL_CONF,
                Some("UTF-8"),
                ResultType::Structural,
            ));
        }

        let model_input = maybe_strip_html(probe, metadata);

        // empty when the model abstains or calls the probe binary
        let model_results = self.model.detect(&model_input);
        log::trace!(
            "mojibuster model({}B input) -> {:?}",
            model_input.len(),
            model_results
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        );
        for r in model_results {
            let name = r.get_charset().name();
            if name == "UTF-8" && utf8 == Utf8Result::NotUtf8 && !utf8_tolerated {
                continue;
            }
            if (name == "UTF-16LE" && wide.invalid_utf16_le)
                || (name == "UTF-16BE" && wide.invalid_utf16_be)
            {
                log::trace!("mojibuster veto {name} (broken surrogates)");
                continue;
            }
            if (name == "UTF-32LE" && wide.invalid_utf32_le)
                || (name == "UTF-32BE" && wide.invalid_utf32_be)
            {
                log::trace!("mojibuster veto {name} (invalid code points)");
                continue;
            }
            // False-CJK veto: Latin/Cyrillic/garbage read as legacy CJK
            if cjk_decode_validator::applies_to(name) {
                let fail_rate =
                    cjk_decode_validator::stripped_failure_rate(&model_input, r.get_charset());
                if fail_rate >= CJK_FAILURE_VETO_THRESHOLD {
                    log::trace!(
                        "mojibuster veto {name} (cjk decode-failure {:.2}%)",
                        fail_rate * 100.0
                    );
                    continue;
                }
            }
            pool.push(r);
        }

        let ranked = sort_and_dedup(pool);
        // only the final top candidate is considered for the rewrite
        let mut final_results = apply_latin_sibling_fallback(probe, ranked);
        let Some(top) = final_results.first().cloned() else {
            log::trace!("mojibuster pool empty -> windows-1252 fallback");
            return windows1252_fallback();
        };
        // 7-bit, NUL-free bytes with C0 controls: the model ran only to
        // catch short BOM-less UTF-16; any other pick decodes like
        // windows-1252
        if ascii_range && !is_wide_unicode(top.get_charset()) {
            log::trace!("mojibuster -> windows-1252 fallback (7-bit with controls)");
            return windows1252_fallback();
        }
        // A lone statistical UTF-16/32 pick: windows-1252 as the
        // alternative decode for JunkFilter to weigh it against.
        if top.get_result_type() == ResultType::Statistical
            && is_wide_unicode(top.get_charset())
            && final_results
                .iter()
                .all(|r| is_wide_unicode(r.get_charset()))
        {
            final_results.push(EncodingResult::with_type(
                win1252(),
                LONE_WIDE_ALTERNATIVE_CONF,
                Some(WIN1252),
                ResultType::Statistical,
            ));
            log::trace!(
                "mojibuster lone wide pick {}: windows-1252 added as the alternative decode",
                top.get_charset().name()
            );
        }
        let structural = top.get_result_type() == ResultType::Structural;
        log::trace!(
            "mojibuster exit ({}) {top}",
            if structural { "top1" } else { "full" }
        );
        // A STRUCTURAL top stands alone, so JunkFilter cannot reopen the
        // ranking for a STATISTICAL CJK pick; a STATISTICAL top keeps the
        // list for it to arbitrate.
        if structural { vec![top] } else { final_results }
    }

    /// `readProbe`: the evidence probe, from the detection's probe cache
    /// when it has one.
    fn read_probe(tis: &mut TikaInputStream, context: &ParseContext) -> io::Result<Arc<Vec<u8>>> {
        let shared = EncodingDetectorContext::from_parse_context(context);
        let (ct, rc) = (PROBE_CONTENT_TARGET as i32, PROBE_RAW_CAP as i32);
        if let Some(shared) = &shared {
            let cached = shared
                .lock()
                .expect("encoding detector context")
                .get_probe_cache()
                .get_kind(evidence_probe::KIND, ct, rc);
            if let Some(cached) = cached {
                return Ok(cached);
            }
        }
        let probe = Arc::new(evidence_probe::read(
            tis,
            PROBE_CONTENT_TARGET,
            PROBE_RAW_CAP,
        )?);
        if let Some(shared) = &shared {
            shared
                .lock()
                .expect("encoding detector context")
                .get_probe_cache_mut()
                .put_kind(Arc::clone(&probe), evidence_probe::KIND, ct, rc);
        }
        Ok(probe)
    }
}

impl EncodingDetector for MojibusterEncodingDetector {
    /// Java dereferences a `null` stream; with none, the probe is Java's
    /// `null` (the windows-1252 fallback).
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        let Some(tis) = tis else {
            return Ok(self.detect_probe(None, Some(metadata)));
        };
        let probe = Self::read_probe(tis, context)?;
        Ok(self.detect_probe(Some(&probe), Some(metadata)))
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.ml.chardetect.MojibusterEncodingDetector"
    }
}

/// windows-1252 at low confidence: callers never see an empty list.
fn windows1252_fallback() -> Vec<EncodingResult> {
    vec![EncodingResult::with_type(
        win1252(),
        FALLBACK_CONFIDENCE,
        Some(WIN1252),
        ResultType::Statistical,
    )]
}

/// `detectIso2022Verified`: ISO-2022-JP/KR/CN by escape sequence, kept only
/// when the decode is real CJK. `probe` is 7-bit with no NUL.
fn detect_iso2022_verified(probe: &[u8]) -> Option<Charset> {
    let cs = rules::detect_iso2022(probe)?;
    // REPLACE on malformed input; Java's catch-all returns null
    let decoded = cs.decode(probe)?;
    let mut cjk = 0;
    let mut fffd = 0;
    for c in decoded.chars() {
        if c == '\u{FFFD}' {
            fffd += 1;
        } else if is_cjk_char(u32::from(c)) {
            cjk += 1;
        }
    }
    // Java's String.length(): UTF-16 units
    let len = decoded.encode_utf16().count();
    (cjk >= ISO2022_MIN_CJK && f64::from(fffd) <= len as f64 * ISO2022_MAX_FFFD_RATE).then_some(cs)
}

/// Han, kana, hangul and CJK punctuation: what ISO-2022-JP/KR/CN carry.
fn is_cjk_char(cp: u32) -> bool {
    (0x3040..=0x30FF).contains(&cp) // hiragana + katakana
        || (0x4E00..=0x9FFF).contains(&cp) // CJK unified
        || (0x3400..=0x4DBF).contains(&cp) // CJK ext A
        || (0xAC00..=0xD7A3).contains(&cp) // hangul syllables
        || (0xFF66..=0xFF9F).contains(&cp) // halfwidth katakana
        || (0x3000..=0x303F).contains(&cp) // CJK symbols/punctuation
}

/// Literal U+FFFD (`EF BF BD`) sequences.
fn count_replacement_chars(probe: &[u8]) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i + 2 < probe.len() {
        if probe[i..i + 3] == [0xEF, 0xBF, 0xBD] {
            n += 1;
            i += 2;
        }
        i += 1;
    }
    n
}

/// `isPureAscii`: no byte from 0x80 up, no NUL, and no C0 control but TAB,
/// LF, FF, CR and ESC. Short BOM-less UTF-16 Thai, Cyrillic or Indic has
/// neither NUL nor high bytes, only C0 controls, so those disqualify.
pub fn is_pure_ascii(probe: &[u8]) -> bool {
    probe
        .iter()
        .all(|&c| c < 0x80 && (c >= 0x20 || matches!(c, b'\t' | b'\n' | 0x0C | b'\r' | 0x1B)))
}

/// No byte from 0x80 up and no NUL.
fn is_ascii_range(probe: &[u8]) -> bool {
    probe.iter().all(|&b| (1..0x80).contains(&b))
}

fn is_wide_unicode(cs: Charset) -> bool {
    let name = cs.name();
    name.starts_with("UTF-16") || name.starts_with("UTF-32")
}

/// `applyLatinSiblingFallback`: relabels the top result windows-1252 when
/// either
/// - it is a single-byte charset decoding `probe` exactly as windows-1252
///   does (the model choosing among identical decodes), or
/// - it is a Western Latin sibling (`IBM850`, `ISO-8859-15`; not MacRoman,
///   whose curly quotes are letters under windows-1252) and windows-1252
///   decodes at least as many cased letters from the high bytes.
///
/// The rest of the ranking is kept.
pub fn apply_latin_sibling_fallback(
    probe: &[u8],
    ranked: Vec<EncodingResult>,
) -> Vec<EncodingResult> {
    let Some(top) = ranked.first() else {
        return ranked;
    };
    let top_cs = top.get_charset();
    let top_name = top_cs.name();
    if top_name == WIN1252 {
        return ranked;
    }
    let win1252 = win1252();
    if !is_wide_unicode(top_cs) && byte_identical_on_probe(probe, top_cs, win1252) {
        return relabel_top(ranked, win1252);
    }
    // Western European only: rewriting Central European, Baltic, Turkish
    // ... labels would corrupt real non-Western content
    if !WESTERN_LATIN_FAMILY.contains(&top_name) || top_name == "x-MacRoman" {
        return ranked;
    }
    let win_letters = count_cased_high_byte_letters(Some(probe), win1252);
    let top_letters = count_cased_high_byte_letters(Some(probe), top_cs);
    // a tie goes to windows-1252
    if win_letters < top_letters {
        return ranked;
    }
    relabel_top(ranked, win1252)
}

fn relabel_top(mut ranked: Vec<EncodingResult>, cs: Charset) -> Vec<EncodingResult> {
    let top = &ranked[0];
    ranked[0] = EncodingResult::with_type(
        cs,
        top.get_confidence(),
        Some(cs.name()),
        top.get_result_type(),
    );
    ranked
}

/// `sortAndDedup`: by trust type (STRUCTURAL, DECLARATIVE, STATISTICAL),
/// then confidence, each charset once. The type comes first: the model
/// pins its winner to 1.0, above the structural candidates' 0.95.
fn sort_and_dedup(mut pool: Vec<EncodingResult>) -> Vec<EncodingResult> {
    // stable, as Java's List.sort; Float.compare orders as total_cmp for
    // these (non-negative) confidences
    pool.sort_by(|a, b| {
        type_rank(a.get_result_type())
            .cmp(&type_rank(b.get_result_type()))
            .then_with(|| b.get_confidence().total_cmp(&a.get_confidence()))
    });
    let mut seen = Vec::new();
    pool.retain(|r| {
        let name = r.get_charset().name();
        let fresh = !seen.contains(&name);
        seen.push(name);
        fresh
    });
    pool
}

fn type_rank(t: ResultType) -> u8 {
    match t {
        ResultType::Structural => 0,
        ResultType::Declarative => 1,
        ResultType::Statistical => 2,
    }
}

/// `maybeStripHtml`: the stripped probe when the content type allows it
/// and the stripper found markup, else `probe`.
fn maybe_strip_html(probe: &[u8], metadata: Option<&Metadata>) -> Vec<u8> {
    // user override, then parser override, then magic, then the header
    let content_type = metadata.and_then(|m| {
        m.get(&tika_core_properties::CONTENT_TYPE_USER_OVERRIDE)
            .or_else(|| m.get(&tika_core_properties::CONTENT_TYPE_PARSER_OVERRIDE))
            .or_else(|| m.get(&tika_core_properties::CONTENT_TYPE_MAGIC_DETECTED))
            .or_else(|| m.get(&http_headers::CONTENT_TYPE))
    });
    if !should_try_strip(content_type) {
        return probe.to_vec();
    }
    let mut dst = vec![0u8; probe.len()];
    let stripped = html_byte_stripper::strip(probe, &mut dst);
    if stripped.tag_count < MIN_TAG_COUNT_TO_USE_STRIP
        && stripped.entity_count < MIN_ENTITY_COUNT_TO_USE_STRIP
    {
        // not markup, or not ASCII-compatible markup
        return probe.to_vec();
    }
    dst.truncate(stripped.length);
    dst
}

/// Strip when the content type says HTML or XML, or is not known yet.
fn should_try_strip(content_type: Option<&str>) -> bool {
    content_type.is_none_or(|ct| {
        let lower = ct.to_lowercase();
        lower.contains("html") || lower.contains("xml")
    })
}
