// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.HighByteLetterStats`: counts that tell
//! sibling single-byte charsets apart by how many letters their high
//! bytes decode to.

use crate::java::lang;
use crate::java::nio::charset::Charset;

/// `countHighBytes(probe)`: the bytes from 0x80 up; `0` for `None`.
pub fn count_high_bytes(probe: Option<&[u8]>) -> usize {
    probe.map_or(0, |p| p.iter().filter(|&&b| b >= 0x80).count())
}

/// `countCasedHighByteLetters(probe, cs)`: the code points from U+0080 up
/// of `probe` decoded as `cs` that are cased letters (`Lu`, `Ll`, `Lt`).
/// The ordinal and superscript indicators ª, º and ⁿ do not count:
/// MacRoman's 0xBB/0xBC are ª/º where windows-1252's 0xBB is », so they
/// would tip MacRoman wherever » appears. `Lo` (CJK) is not cased. `0` for
/// `None` or a charset without a ported decoder (Java decodes every JDK
/// charset).
pub fn count_cased_high_byte_letters(probe: Option<&[u8]>, cs: Charset) -> usize {
    let Some(probe) = probe else {
        return 0;
    };
    let Some(decoded) = cs.decode(probe) else {
        return 0;
    };
    decoded
        .chars()
        .map(u32::from)
        .filter(|&cp| cp >= 0x80 && is_cased_latinish_letter(cp))
        .count()
}

fn is_cased_latinish_letter(cp: u32) -> bool {
    // ª, º, ⁿ: ordinal / superscript indicators
    !matches!(cp, 0x00AA | 0x00BA | 0x207F) && lang::is_cased_letter(cp)
}
