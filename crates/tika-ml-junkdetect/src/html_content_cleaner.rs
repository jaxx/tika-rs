// SPDX-License-Identifier: Apache-2.0

//! Port of `HtmlContentCleaner`: junk detection's HTML-to-text cleaning.
//! Tags are stripped, then entities *expanded* to code points, for training
//! and inference alike. Unlike charset detection's
//! [`strip_tags_and_entities`](tika_encoding_detector_mojibuster::html_byte_stripper::strip_tags_and_entities),
//! which drops entities as charset-neutral noise, the expanded code points
//! (cross-script under a wrong decoding) are what expose mojibake.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use tika_core::java::lang::new_string_utf8;
use tika_encoding_detector_mojibuster::html_byte_stripper::strip_tags;

/// Java's `\d` is ASCII.
static ENTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"&(?:#[xX]([0-9a-fA-F]+)|#([0-9]+)|(amp|lt|gt|quot|apos|nbsp|copy|reg));")
        .expect("entity pattern")
});

/// WHATWG remaps numeric references 0x80-0x9F to these windows-1252
/// characters; `None` = kept.
const C1_REMAP: [Option<char>; 32] = [
    Some('\u{20AC}'),
    None,
    Some('\u{201A}'),
    Some('\u{0192}'),
    Some('\u{201E}'),
    Some('\u{2026}'),
    Some('\u{2020}'),
    Some('\u{2021}'),
    Some('\u{02C6}'),
    Some('\u{2030}'),
    Some('\u{0160}'),
    Some('\u{2039}'),
    Some('\u{0152}'),
    None,
    Some('\u{017D}'),
    None,
    None,
    Some('\u{2018}'),
    Some('\u{2019}'),
    Some('\u{201C}'),
    Some('\u{201D}'),
    Some('\u{2022}'),
    Some('\u{2013}'),
    Some('\u{2014}'),
    Some('\u{02DC}'),
    Some('\u{2122}'),
    Some('\u{0161}'),
    Some('\u{203A}'),
    Some('\u{0153}'),
    None,
    Some('\u{017E}'),
    Some('\u{0178}'),
];

/// `clean(s)`: tags stripped (entities kept through the strip), then
/// entities expanded. Plain text passes through all but unchanged.
pub fn clean(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    // the byte stripper on the UTF-8 form; stripTags keeps the entities
    let u = s.as_bytes();
    let mut dst = vec![0u8; u.len()];
    let r = strip_tags(u, &mut dst);
    let tagless = if r.tag_count > 0 && r.length > 0 {
        new_string_utf8(&dst[..r.length])
    } else {
        s.to_string()
    };
    expand_html_entities(&tagless)
}

/// `expandHtmlEntities(s)`: numeric references (`&#169;`, `&#xA9;`) decoded
/// as a browser does (WHATWG "numeric character reference end state"), a
/// few common named entities mapped, other named entities left as they are.
/// One pass, so an expansion is never read again (`&#38;#x41;` stays
/// `&#x41;`).
pub fn expand_html_entities(s: &str) -> String {
    ENTITY
        .replace_all(s, |c: &Captures| {
            if let Some(hex) = c.get(1) {
                return numeric_reference(hex.as_str(), 16).to_string();
            }
            if let Some(dec) = c.get(2) {
                return numeric_reference(dec.as_str(), 10).to_string();
            }
            match &c[3] {
                "amp" => "&",
                "lt" => "<",
                "gt" => ">",
                "quot" => "\"",
                "apos" => "'",
                "nbsp" => "\u{A0}",
                "copy" => "©",
                _ => "®",
            }
            .to_string()
        })
        .into_owned()
}

/// NUL, surrogates and values past U+10FFFF become U+FFFD; 0x80-0x9F map
/// through windows-1252.
fn numeric_reference(digits: &str, radix: u32) -> char {
    // leading zeros dropped, one digit kept
    let start = digits.len() - digits.trim_start_matches('0').len();
    let start = start.min(digits.len() - 1);
    let significant = &digits[start..];
    let cp = if significant.len() <= 7 {
        u32::from_str_radix(significant, radix).ok()
    } else {
        None
    };
    let Some(cp) = cp.filter(|&cp| cp > 0) else {
        return '\u{FFFD}';
    };
    if (0x80..=0x9F).contains(&cp)
        && let Some(c) = C1_REMAP[(cp - 0x80) as usize]
    {
        return c;
    }
    // surrogates and values past U+10FFFF are not chars
    char::from_u32(cp).unwrap_or('\u{FFFD}')
}
