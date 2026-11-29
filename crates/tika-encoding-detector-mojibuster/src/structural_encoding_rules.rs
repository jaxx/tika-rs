// SPDX-License-Identifier: Apache-2.0

//! Port of `StructuralEncodingRules`: rule-based checks that run before
//! the statistical model: pure ASCII, the ISO-2022 and HZ escapes, the
//! EBCDIC charsets whose letters sit below 0x80, and the UTF-8 grammar.
//! Java's `(bytes, offset, length)` overloads are slices here.

use tika_core::java::nio::charset::Charset;

/// ISO-2022's ESC.
const ESC: u8 = 0x1B;

/// The share of IBM424 Hebrew-letter bytes (0x41-0x49, 0x51-0x59,
/// 0x62-0x6A) that confirms IBM424; conservative, since those are Latin
/// letters in ASCII.
const IBM424_HEBREW_THRESHOLD: f64 = 0.12;

/// IBM424 has every letter below 0x80; IBM420 (Arabic) maps many to bytes
/// from 0x80 up (~40-50%). Above this high-byte share the probe is not
/// IBM424.
const IBM424_MAX_HIGH_BYTE_RATIO: f64 = 0.15;

/// The share of IBM500 Latin-letter bytes that confirms IBM500 (Latin text
/// has ~60-70%).
const IBM500_LATIN_THRESHOLD: f64 = 0.25;

fn charset(name: &str) -> Charset {
    Charset::for_name(name).expect("a JDK charset")
}

/// `checkAscii`: no byte from 0x80 up (ASCII is a subset of UTF-8).
pub fn check_ascii(bytes: &[u8]) -> bool {
    bytes.iter().all(|&b| b < 0x80)
}

/// `detectIso2022`: ISO-2022-JP, -KR or -CN from the first `ESC $`
/// designation (`ESC $ B`/`@`/`(` JP, `ESC $ ) C` KR, `ESC $ ) A`/`G`
/// and `ESC $ *` CN); JP when it cannot tell. `None` without one.
pub fn detect_iso2022(bytes: &[u8]) -> Option<Charset> {
    let end = bytes.len();
    for i in 0..end.saturating_sub(1) {
        if bytes[i] != ESC || bytes[i + 1] != 0x24 {
            // `ESC (` (single-byte designations) is in every variant
            continue;
        }
        if i + 2 >= end {
            return Some(charset("ISO-2022-JP"));
        }
        return Some(match bytes[i + 2] {
            0x29 => {
                if i + 3 >= end {
                    charset("ISO-2022-JP")
                } else {
                    match bytes[i + 3] {
                        0x43 => charset("ISO-2022-KR"),
                        0x41 | 0x47 => charset("ISO-2022-CN"),
                        _ => charset("ISO-2022-JP"),
                    }
                }
            }
            0x2A => charset("ISO-2022-CN"),
            // 0x42, 0x40, 0x28 (JIS X 0208/0212) and unknown designations
            _ => charset("ISO-2022-JP"),
        });
    }
    None
}

/// `checkHz`: an HZ-GB-2312 shift, `~{` or `~}`.
pub fn check_hz(bytes: &[u8]) -> bool {
    bytes
        .windows(2)
        .any(|w| w[0] == 0x7E && (w[1] == 0x7B || w[1] == 0x7D))
}

/// Whether `b` (after `prev`) counts as an EBCDIC space: 0x40 that is not
/// a Shift_JIS trail byte.
fn is_ebcdic_space(b: u8, prev: Option<u8>) -> bool {
    b == 0x40 && !prev.is_some_and(|p| (0x81..=0x9F).contains(&p) || (0xE0..=0xFC).contains(&p))
}

/// `isEbcdicLikely`: the EBCDIC space 0x40 is at least 3% of the first
/// 4096 bytes and more than three times the ASCII space. A negative gate:
/// `false` rules every EBCDIC charset out. `false` under 8 bytes.
pub fn is_ebcdic_likely(bytes: Option<&[u8]>) -> bool {
    let Some(bytes) = bytes.filter(|b| b.len() >= 8) else {
        return false;
    };
    let sample = bytes.len().min(4096);
    let (mut ebcdic_space, mut ascii_space) = (0usize, 0usize);
    let mut prev = None;
    for &b in &bytes[..sample] {
        if b == 0x40 {
            if is_ebcdic_space(b, prev) {
                ebcdic_space += 1;
            }
        } else if b == 0x20 {
            ascii_space += 1;
        }
        prev = Some(b);
    }
    ebcdic_space as f64 >= sample as f64 * 0.03 && ebcdic_space > ascii_space * 3
}

/// `checkIbm424`: IBM424 (EBCDIC Hebrew), whose letters are all below
/// 0x80 where the model does not look: EBCDIC spacing, Hebrew-letter
/// density, and few high bytes (IBM420 has many).
pub fn check_ibm424(bytes: &[u8]) -> bool {
    if bytes.len() < 8 {
        return false;
    }
    let sample = bytes.len().min(4096);
    let (mut ebcdic_space, mut ascii_space, mut hebrew, mut high) =
        (0usize, 0usize, 0usize, 0usize);
    let mut prev = None;
    for &b in &bytes[..sample] {
        if b == 0x40 {
            if is_ebcdic_space(b, prev) {
                ebcdic_space += 1;
            }
        } else if b == 0x20 {
            ascii_space += 1;
        } else if matches!(b, 0x41..=0x49 | 0x51..=0x59 | 0x62..=0x6A) {
            hebrew += 1;
        }
        if b >= 0x80 {
            high += 1;
        }
        prev = Some(b);
    }
    let sample = sample as f64;
    let ebcdic_likely = ebcdic_space as f64 >= sample * 0.03 && ebcdic_space > ascii_space * 3;
    let hebrew_dense = hebrew as f64 > sample * IBM424_HEBREW_THRESHOLD;
    let low_byte_charset = (high as f64) < sample * IBM424_MAX_HIGH_BYTE_RATIO;
    ebcdic_likely && hebrew_dense && low_byte_charset
}

/// `checkIbm500`: IBM500 (International EBCDIC), every Latin letter from
/// 0x80 up: EBCDIC spacing and Latin-letter density. Short probes confuse
/// the model between EBCDIC charsets; ask [`check_ibm424`] first.
pub fn check_ibm500(bytes: &[u8]) -> bool {
    if bytes.len() < 8 {
        return false;
    }
    let sample = bytes.len().min(4096);
    let (mut ebcdic_space, mut ascii_space, mut latin) = (0usize, 0usize, 0usize);
    let mut prev = None;
    for &b in &bytes[..sample] {
        if b == 0x40 {
            if is_ebcdic_space(b, prev) {
                ebcdic_space += 1;
            }
        } else if b == 0x20 {
            ascii_space += 1;
        } else if matches!(
            b,
            0x81..=0x89 | 0x91..=0x99 | 0xA2..=0xA9 | 0xC1..=0xC9 | 0xD1..=0xD9 | 0xE2..=0xE9
        ) {
            latin += 1;
        }
        prev = Some(b);
    }
    let sample = sample as f64;
    ebcdic_space as f64 >= sample * 0.03
        && ebcdic_space > ascii_space * 3
        && latin as f64 > sample * IBM500_LATIN_THRESHOLD
}

/// `hasCrlfBytes`: a CR LF pair, weak evidence of a Windows origin (a bare
/// CR is classic Mac OS).
pub fn has_crlf_bytes(bytes: &[u8]) -> bool {
    bytes.windows(2).any(|w| w == [0x0D, 0x0A])
}

/// `hasC1Bytes`: a byte in 0x80-0x9F, never text in ISO-8859-X but
/// printable in windows-125X.
pub fn has_c1_bytes(bytes: &[u8]) -> bool {
    bytes.iter().any(|b| (0x80..=0x9F).contains(b))
}

/// `hasGb18030FourByteSequence`: a lead 0x81-0xFE, a digit, 0x81-0xFE, a
/// digit: impossible in GBK and GB2312.
pub fn has_gb18030_four_byte_sequence(bytes: &[u8]) -> bool {
    let lead = |b: u8| (0x81..=0xFE).contains(&b);
    bytes
        .windows(4)
        .any(|w| lead(w[0]) && w[1].is_ascii_digit() && lead(w[2]) && w[3].is_ascii_digit())
}

/// `checkIso2022Jp`.
#[deprecated(note = "use detect_iso2022, which tells JP, KR and CN apart")]
pub fn check_iso2022_jp(bytes: &[u8]) -> bool {
    detect_iso2022(bytes).is_some()
}

/// `checkUtf8`: [`utf8_stats`] collapsed to a [`Utf8Result`].
pub fn check_utf8(bytes: &[u8]) -> Utf8Result {
    utf8_stats(bytes).to_result()
}

/// `hasWideUtf8Sequence`: a complete 3- or 4-byte UTF-8 sequence (lead
/// 0xE0-0xF4), which a legacy two-byte CJK pair cannot fake. Width only:
/// the caller knows the bytes are valid UTF-8.
pub fn has_wide_utf8_sequence(bytes: &[u8]) -> bool {
    let end = bytes.len();
    (0..end).any(|i| {
        let b = bytes[i];
        if !(0xE0..=0xF4).contains(&b) {
            return false;
        }
        let seq_len = if b >= 0xF0 { 4 } else { 3 };
        // a lead cut off at the end is no proof
        i + seq_len <= end && bytes[i + 1..i + seq_len].iter().all(|&c| is_cont(c))
    })
}

fn is_cont(b: u8) -> bool {
    (0x80..=0xBF).contains(&b)
}

/// `StructuralEncodingRules.Utf8Stats`: the UTF-8 structure of a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf8Stats {
    /// Malformed-sequence events, one per bad lead, orphan continuation,
    /// overlong, surrogate or out-of-range code point (one U+FFFD each in
    /// Java's decode). A sequence cut off at the end is not one.
    pub errors: usize,
    /// Complete valid multi-byte sequences.
    pub sequences: usize,
    /// The sample ends in a cut-off sequence whose continuations cannot be
    /// UTF-8 (`E0 41`): not an error event, but not UTF-8 either.
    pub truncated_tail_invalid: bool,
}

impl Utf8Stats {
    pub fn errors(&self) -> usize {
        self.errors
    }

    pub fn sequences(&self) -> usize {
        self.sequences
    }

    pub fn truncated_tail_invalid(&self) -> bool {
        self.truncated_tail_invalid
    }

    /// `toResult()`: any invalidity is NOT_UTF8; else a complete
    /// multi-byte sequence is LIKELY_UTF8; else (ASCII, or only a cut-off
    /// lead) AMBIGUOUS.
    pub fn to_result(&self) -> Utf8Result {
        if self.errors > 0 || self.truncated_tail_invalid {
            Utf8Result::NotUtf8
        } else if self.sequences > 0 {
            Utf8Result::LikelyUtf8
        } else {
            Utf8Result::Ambiguous
        }
    }
}

/// `utf8Stats`: one pass over the whole sample, resyncing after each
/// error.
pub fn utf8_stats(bytes: &[u8]) -> Utf8Stats {
    let (mut errors, mut sequences) = (0, 0);
    let mut truncated_tail_invalid = false;
    let end = bytes.len();
    let mut i = 0;
    while i < end {
        let b = bytes[i];
        if b < 0x80 {
            i += 1;
            continue;
        }
        let seq_len = match b {
            // 5- and 6-byte sequences are not Unicode
            0xF8.. => 0,
            0xF0.. => 4,
            0xE0.. => 3,
            0xC0.. => 2,
            // a continuation without a lead
            _ => 0,
        };
        if seq_len == 0 || (seq_len == 2 && b <= 0xC1) {
            // ... or an overlong
            errors += 1;
            i += 1;
            continue;
        }
        if end - i < seq_len {
            // cut off at the end: not an error event, but a provably bad
            // continuation still rules UTF-8 out
            truncated_tail_invalid = bytes[i + 1..].iter().any(|&c| !is_cont(c));
            break;
        }
        if !bytes[i + 1..i + seq_len].iter().all(|&c| is_cont(c)) {
            errors += 1;
            // skip the whole intended sequence: its orphaned continuations
            // are not more events
            i += seq_len;
            continue;
        }
        let cont = |k: usize| u32::from(bytes[i + k] & 0x3F);
        let bad_code_point = match seq_len {
            3 => {
                let cp = (u32::from(b & 0x0F) << 12) | (cont(1) << 6) | cont(2);
                cp < 0x0800 || (0xD800..=0xDFFF).contains(&cp)
            }
            4 => {
                let cp = (u32::from(b & 0x07) << 18) | (cont(1) << 12) | (cont(2) << 6) | cont(3);
                !(0x10000..=0x10FFFF).contains(&cp)
            }
            _ => false,
        };
        if bad_code_point {
            errors += 1;
        } else {
            sequences += 1;
        }
        i += seq_len;
    }
    Utf8Stats {
        errors,
        sequences,
        truncated_tail_invalid,
    }
}

/// `utf8SequenceLength(b, i)`: the length (2-4) of a grammatical UTF-8
/// sequence at `i`, else `0`. Grammar only (no overlong, surrogate or
/// range checks beyond the leads C2-F4).
pub fn utf8_sequence_length(b: &[u8], i: usize) -> usize {
    let len = match b[i] {
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return 0,
    };
    if i + len > b.len() || !b[i + 1..i + len].iter().all(|&c| is_cont(c)) {
        return 0;
    }
    len
}

/// `countUtf8Errors`: [`Utf8Stats::errors`].
pub fn count_utf8_errors(bytes: &[u8]) -> usize {
    utf8_stats(bytes).errors
}

/// `countUtf8Sequences`: [`Utf8Stats::sequences`].
pub fn count_utf8_sequences(bytes: &[u8]) -> usize {
    utf8_stats(bytes).sequences
}

/// `StructuralEncodingRules.Utf8Result`: what the UTF-8 grammar says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Utf8Result {
    /// Valid, with a complete multi-byte sequence. Not a guarantee (short
    /// CJK probes pass by coincidence at ≤0.77% at 16 bytes): a candidate,
    /// not a winner.
    LikelyUtf8,
    /// An invalid sequence.
    NotUtf8,
    /// Valid but without a complete multi-byte sequence.
    Ambiguous,
}

impl Utf8Result {
    /// `isDecisive()`: not [`Ambiguous`](Self::Ambiguous).
    pub fn is_decisive(&self) -> bool {
        *self != Utf8Result::Ambiguous
    }

    /// `toCharset()`: UTF-8 for [`LikelyUtf8`](Self::LikelyUtf8); Java
    /// throws `IllegalStateException` for the others, here `None`.
    pub fn to_charset(&self) -> Option<Charset> {
        (*self == Utf8Result::LikelyUtf8).then(|| charset("UTF-8"))
    }
}

impl std::fmt::Display for Utf8Result {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Utf8Result::LikelyUtf8 => "LIKELY_UTF8",
            Utf8Result::NotUtf8 => "NOT_UTF8",
            Utf8Result::Ambiguous => "AMBIGUOUS",
        })
    }
}
