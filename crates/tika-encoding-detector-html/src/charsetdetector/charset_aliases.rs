// SPDX-License-Identifier: Apache-2.0

//! Port of `charsetdetector.CharsetAliases`: the WHATWG label table, with
//! the MS949 labels resolving to `x-windows-949` (a strict superset of
//! EUC-KR; the spec's EUC-KR loses its extension syllables).

use std::collections::HashMap;
use std::sync::LazyLock;

use tika_core::java::nio::charset::Charset;

use super::charsets::{replacement_charset, x_user_defined_charset};
use crate::first_charset;
use crate::tika_html_charset_aliases::*;

/// `addAll()`'s JDK entries, in Java's order.
const TABLE: LabelTable = &[
    BIG5,
    EUC_JP,
    EUC_KR,
    MS949,
    GBK,
    IBM866,
    ISO_2022_JP,
    (
        &["ISO-8859-10", "ISO-8859-4"],
        &[
            "csisolatin6",
            "iso-8859-10",
            "iso-ir-157",
            "iso8859-10",
            "iso885910",
            "l6",
            "latin6",
        ],
    ),
    ISO_8859_13,
    (
        &["ISO-8859-14", "ISO-8859-1"],
        &["iso-8859-14", "iso8859-14", "iso885914"],
    ),
    ISO_8859_15,
    (&["ISO-8859-16", "ISO-8859-1"], &["iso-8859-16"]),
    ISO_8859_2,
    ISO_8859_3,
    ISO_8859_4,
    ISO_8859_5,
    ISO_8859_6,
    ISO_8859_7,
    // should decode in visual order; not implemented in Tika
    ISO_8859_8,
    ISO_8859_8_I,
    KOI8_R,
    KOI8_U,
    SHIFT_JIS,
    UTF_16BE,
    UTF_16LE,
    UTF_8,
    GB18030,
    WINDOWS_1250,
    WINDOWS_1251,
    WINDOWS_1252,
    WINDOWS_1253,
    WINDOWS_1254,
    WINDOWS_1255,
    WINDOWS_1256,
    WINDOWS_1257,
    WINDOWS_1258,
    WINDOWS_874,
    MAC_CYRILLIC,
    MAC_ROMAN,
];

static CHARSETS_BY_LABEL: LazyLock<HashMap<&'static str, Charset>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    for (names, labels) in TABLE {
        // Java: ISO-8859-1, the one extended charset every JVM has, when
        // the JDK has none of the names
        let cs = first_charset(names)
            .unwrap_or_else(|| Charset::for_name("ISO-8859-1").expect("ISO-8859-1"));
        for label in *labels {
            m.insert(*label, cs);
        }
    }
    for label in [
        "csiso2022kr",
        "hz-gb-2312",
        "iso-2022-cn",
        "iso-2022-cn-ext",
        "iso-2022-kr",
        "replacement",
    ] {
        m.insert(label, replacement_charset());
    }
    m.insert("x-user-defined", x_user_defined_charset());
    m
});

/// `getCharsetByLabel(label)`.
pub(crate) fn get_charset_by_label(label: &str) -> Option<Charset> {
    CHARSETS_BY_LABEL
        .get(java_trim(label).to_lowercase().as_str())
        .copied()
}
