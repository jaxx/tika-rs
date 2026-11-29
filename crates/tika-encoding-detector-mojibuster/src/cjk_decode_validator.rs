// SPDX-License-Identifier: Apache-2.0

//! Port of `CjkDecodeValidator`: a structural veto on false CJK. A Latin,
//! Cyrillic or garbage page taken for a legacy CJK charset decodes with
//! many malformed or unmappable sequences; real CJK decodes cleanly.
//!
//! The decode is under the vendor superset (`CharsetSupersets`), so vendor
//! extensions are not failures, and embedded UTF-8 is skipped in place
//! (not removed: a real CJK char can look like UTF-8, and removing it would
//! misalign the stream).

use tika_core::detect::charset_supersets;
use tika_core::java::nio::charset::Charset;

use crate::structural_encoding_rules::utf8_sequence_length;

/// The fewest legacy (non-UTF-8) high bytes the rate is trusted with.
pub const MIN_HIGH_BYTES: usize = 30;

/// `strippedFailureRate(bytes, cjkCharset)`: failures per legacy high
/// byte under `cjk_charset`'s superset, embedded UTF-8 skipped; `1.0` for
/// pure UTF-8 (no legacy high byte, at least [`MIN_HIGH_BYTES`] UTF-8
/// sequences: real legacy CJK always has leads that are no UTF-8 start);
/// `-1.0` with too little evidence. Each high byte decodes as Java's
/// one-char `CharsetDecoder.decode` over at most four bytes
/// (`CharsetDecoder::decode_first_char`); a charset without a ported
/// decoder fails every byte.
pub fn stripped_failure_rate(bytes: &[u8], cjk_charset: Charset) -> f64 {
    let mut decoder = charset_supersets::decode_as(cjk_charset).new_decoder();
    let n = bytes.len();
    let (mut fail, mut n_high, mut n_utf8_seqs) = (0usize, 0usize, 0usize);
    let mut i = 0;
    while i < n {
        if bytes[i] < 0x80 {
            i += 1;
            continue;
        }
        let ulen = utf8_sequence_length(bytes, i);
        if ulen > 0 {
            // embedded UTF-8: not legacy content
            n_utf8_seqs += 1;
            i += ulen;
            continue;
        }
        n_high += 1;
        let window = &bytes[i..n.min(i + 4)];
        match decoder.as_mut().map(|d| d.decode_first_char(window)) {
            Some(Ok(consumed)) => i += consumed.max(1),
            _ => {
                fail += 1;
                i += 1;
            }
        }
    }
    if n_high < MIN_HIGH_BYTES {
        return if n_high == 0 && n_utf8_seqs >= MIN_HIGH_BYTES {
            1.0
        } else {
            -1.0
        };
    }
    fail as f64 / n_high as f64
}

/// `appliesTo(charsetName)`: the legacy multi-byte CJK charsets (not the
/// escape-based ISO-2022 ones, nor single-byte).
pub fn applies_to(charset_name: &str) -> bool {
    let name = charset_name.to_lowercase();
    if name.contains("2022") {
        return false;
    }
    ["gb", "big5", "euc", "shift", "jis", "949"]
        .iter()
        .any(|s| name.contains(s))
}
