// SPDX-License-Identifier: Apache-2.0

//! `DecodeEquivalence`: a cheap byte-wise decode-equivalence check for
//! single-byte charsets.
//!
//! A single-byte codepage maps each byte value to a fixed char, so two
//! of them decode a probe identically if their tables agree on every byte
//! value in it. ASCII bytes (below `0x80`) are skipped: the check is "do
//! these charsets agree on every high byte in this probe?"

use tika_core::java::nio::charset::Charset;

/// `byteIdenticalOnProbe`: whether `probe` decodes to the same chars
/// under `a` and `b`, comparing only its high bytes. `false` when either
/// charset has no single-byte table (multi-byte, stateful, or not
/// ported).
pub fn byte_identical_on_probe(probe: &[u8], a: Charset, b: Charset) -> bool {
    if a == b {
        return true;
    }
    let (Some(ta), Some(tb)) = (table_for(a), table_for(b)) else {
        return false;
    };
    probe
        .iter()
        .filter(|&&v| v >= 0x80)
        .all(|&v| ta[v as usize] == tb[v as usize])
}

/// `tableFor`: the charset's 256-entry byte-to-char table (U+FFFD where
/// unmapped), or `None` if it is not single-byte. Java builds it by
/// decoding each byte value and checking the encoder's
/// `maxBytesPerChar`; here it is the ported decoder's own table.
pub fn table_for(cs: Charset) -> Option<[u16; 256]> {
    cs.single_byte_table()
}
