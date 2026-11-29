// SPDX-License-Identifier: Apache-2.0

//! `WideUnicodeDetector`: structural analysis for UTF-32 LE/BE, plus
//! UTF-16 surrogate validity flags. An internal stage of
//! `MojibusterEncodingDetector`, not an `EncodingDetector`; it expects
//! the BOM already stripped.
//!
//! UTF-32: every 4-byte group is read as a 32-bit integer in both orders
//! and checked for being a code point (0 to 0x10FFFF, not a surrogate).
//! The valid range is 0.004% of the 32-bit space, so other data almost
//! always fails at once (after ICU4J's `CharsetRecog_UTF_32`).
//!
//! UTF-16: positive detection is the model's job; this only flags
//! structurally impossible surrogate sequences under each byte order, so
//! the caller can suppress the model's UTF-16 labels. A high surrogate in
//! the last code unit is a pair cut by the probe's end, not an error.

use tika_core::java::nio::charset::Charset;

/// `WideUnicodeDetector.Result`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WideResult {
    /// the positively detected charset, if any
    pub charset: Option<Charset>,
    /// the probe holds invalid UTF-16BE surrogate sequences
    pub invalid_utf16_be: bool,
    /// the probe holds invalid UTF-16LE surrogate sequences
    pub invalid_utf16_le: bool,
    /// some 4-byte group is not a code point under UTF-32BE
    pub invalid_utf32_be: bool,
    /// some 4-byte group is not a code point under UTF-32LE
    pub invalid_utf32_le: bool,
}

impl WideResult {
    /// `Result.EMPTY`.
    pub const EMPTY: WideResult = WideResult {
        charset: None,
        invalid_utf16_be: false,
        invalid_utf16_le: false,
        invalid_utf32_be: false,
        invalid_utf32_le: false,
    };
}

/// The fewest non-NUL valid code points for a UTF-32 detection: two random
/// 4-byte values both being code points has a chance of about 1.6e-11.
const UTF32_MIN_VALID: usize = 2;

/// `analyze(bytes, offset, length)` (over the slice): UTF-32 or nothing,
/// with the invalidity flags. Fewer than 8 bytes give
/// [`WideResult::EMPTY`].
pub fn analyze(bytes: &[u8]) -> WideResult {
    if bytes.len() < 8 {
        return WideResult::EMPTY;
    }
    // UTF-32 before UTF-16: Latin UTF-32 also has the UTF-16 null columns
    let utf32 = utf32_invalid(bytes);
    let invalid_be = utf32.invalid_be > 0;
    let invalid_le = utf32.invalid_le > 0;
    // all-NUL groups are code points under both orders but evidence of
    // nothing (NUL-led logs)
    if !invalid_be && utf32.non_nul >= UTF32_MIN_VALID {
        return WideResult {
            charset: Charset::for_name("UTF-32BE").ok(),
            invalid_utf32_le: invalid_le,
            ..WideResult::EMPTY
        };
    }
    if !invalid_le && utf32.non_nul >= UTF32_MIN_VALID {
        return WideResult {
            charset: Charset::for_name("UTF-32LE").ok(),
            invalid_utf32_be: invalid_be,
            ..WideResult::EMPTY
        };
    }
    let utf16 = try_utf16(bytes);
    WideResult {
        charset: None,
        invalid_utf16_be: utf16.invalid_utf16_be,
        invalid_utf16_le: utf16.invalid_utf16_le,
        invalid_utf32_be: invalid_be,
        invalid_utf32_le: invalid_le,
    }
}

/// `analyze(bytes)` for a nullable array.
pub fn analyze_opt(bytes: Option<&[u8]>) -> WideResult {
    bytes.map_or(WideResult::EMPTY, analyze)
}

/// `detect(bytes)`: only the detected charset.
pub fn detect(bytes: Option<&[u8]>) -> Option<Charset> {
    analyze_opt(bytes).charset
}

struct Utf32Counts {
    invalid_be: usize,
    invalid_le: usize,
    non_nul: usize,
}

fn is_code_point(cp: u32) -> bool {
    cp <= 0x10FFFF && !(0xD800..=0xDFFF).contains(&cp)
}

/// The 4-byte groups that are not code points under each order, and the
/// non-NUL groups, over the whole probe (a 512-byte sample let ar symbol
/// tables and zero-led disk images through as UTF-32BE).
fn utf32_invalid(bytes: &[u8]) -> Utf32Counts {
    let mut c = Utf32Counts {
        invalid_be: 0,
        invalid_le: 0,
        non_nul: 0,
    };
    for &g in bytes.as_chunks::<4>().0 {
        if g != [0; 4] {
            c.non_nul += 1;
        }
        if !is_code_point(u32::from_be_bytes(g)) {
            c.invalid_be += 1;
        }
        if !is_code_point(u32::from_le_bytes(g)) {
            c.invalid_le += 1;
        }
    }
    c
}

/// One byte order's surrogate state.
#[derive(Default)]
struct Surrogates {
    await_low: bool,
    invalid: bool,
}

impl Surrogates {
    /// `hi` is the unit's high byte.
    fn unit(&mut self, hi: u8) {
        if self.invalid {
            return;
        }
        let high = (0xD8..=0xDB).contains(&hi);
        let low = (0xDC..=0xDF).contains(&hi);
        if self.await_low {
            if low {
                self.await_low = false;
            } else {
                self.invalid = true;
            }
        } else if high {
            self.await_low = true;
        } else if low {
            self.invalid = true;
        }
    }
}

/// The surrogate-validation scan: invalidity flags only.
fn try_utf16(bytes: &[u8]) -> WideResult {
    let sample_len = bytes.len() / 2 * 2;
    if sample_len < 8 {
        return WideResult::EMPTY;
    }
    let mut be = Surrogates::default();
    let mut le = Surrogates::default();
    for pair in bytes[..sample_len].as_chunks::<2>().0 {
        be.unit(pair[0]);
        le.unit(pair[1]);
    }
    // Java checks a high surrogate ending the scan against one more unit
    // when `sampleLen + 1 < length`, which never holds: at the probe end
    // the pair was cut, no evidence either way
    WideResult {
        invalid_utf16_be: be.invalid,
        invalid_utf16_le: le.invalid,
        ..WideResult::EMPTY
    }
}
