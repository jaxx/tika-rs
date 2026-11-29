// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.html.TikaHtmlCharsetAliases`: Tika's
//! curated subset of the WHATWG label table. It departs from the spec in
//! three places: no `replacement` charset for ISO-2022-KR/-CN and
//! HZ-GB-2312 (the labels stay unmapped), no ISO-8859-10/14/16 downgrades
//! (they resolve through `Charset.forName`), and the MS949 labels resolve
//! to `x-windows-949`, not EUC-KR.

use std::collections::HashMap;
use std::sync::LazyLock;

use tika_core::java::nio::charset::Charset;

use crate::first_charset;

/// Each entry: the charset names to try in order, then its labels.
pub(crate) type LabelTable = &'static [(&'static [&'static str], &'static [&'static str])];

pub(crate) const BIG5: (&[&str], &[&str]) = (
    &["Big5"],
    &["big5", "big5-hkscs", "cn-big5", "csbig5", "x-x-big5"],
);
pub(crate) const EUC_JP: (&[&str], &[&str]) =
    (&["EUC-JP"], &["cseucpkdfmtjapanese", "euc-jp", "x-euc-jp"]);
pub(crate) const EUC_KR: (&[&str], &[&str]) = (
    &["EUC-KR"],
    &[
        "cseuckr",
        "csksc56011987",
        "euc-kr",
        "iso-ir-149",
        "korean",
        "ks_c_5601-1987",
        "ks_c_5601-1989",
        "ksc5601",
        "ksc_5601",
    ],
);
/// windows-949 / MS949 / CP949 are supersets of EUC-KR.
pub(crate) const MS949: (&[&str], &[&str]) =
    (&["x-windows-949"], &["windows-949", "ms949", "cp949"]);
pub(crate) const GBK: (&[&str], &[&str]) = (
    &["GBK"],
    &[
        "chinese",
        "csgb2312",
        "csiso58gb231280",
        "gb2312",
        "gb_2312",
        "gb_2312-80",
        "gbk",
        "iso-ir-58",
        "x-gbk",
    ],
);
pub(crate) const IBM866: (&[&str], &[&str]) =
    (&["IBM866"], &["866", "cp866", "csibm866", "ibm866"]);
pub(crate) const ISO_2022_JP: (&[&str], &[&str]) =
    (&["ISO-2022-JP"], &["csiso2022jp", "iso-2022-jp"]);
pub(crate) const ISO_8859_13: (&[&str], &[&str]) = (
    &["ISO-8859-13"],
    &["iso-8859-13", "iso8859-13", "iso885913"],
);
pub(crate) const ISO_8859_15: (&[&str], &[&str]) = (
    &["ISO-8859-15"],
    &[
        "csisolatin9",
        "iso-8859-15",
        "iso8859-15",
        "iso885915",
        "iso_8859-15",
        "l9",
    ],
);
pub(crate) const ISO_8859_2: (&[&str], &[&str]) = (
    &["ISO-8859-2"],
    &[
        "csisolatin2",
        "iso-8859-2",
        "iso-ir-101",
        "iso8859-2",
        "iso88592",
        "iso_8859-2",
        "iso_8859-2:1987",
        "l2",
        "latin2",
    ],
);
pub(crate) const ISO_8859_3: (&[&str], &[&str]) = (
    &["ISO-8859-3"],
    &[
        "csisolatin3",
        "iso-8859-3",
        "iso-ir-109",
        "iso8859-3",
        "iso88593",
        "iso_8859-3",
        "iso_8859-3:1988",
        "l3",
        "latin3",
    ],
);
pub(crate) const ISO_8859_4: (&[&str], &[&str]) = (
    &["ISO-8859-4"],
    &[
        "csisolatin4",
        "iso-8859-4",
        "iso-ir-110",
        "iso8859-4",
        "iso88594",
        "iso_8859-4",
        "iso_8859-4:1988",
        "l4",
        "latin4",
    ],
);
pub(crate) const ISO_8859_5: (&[&str], &[&str]) = (
    &["ISO-8859-5"],
    &[
        "csisolatincyrillic",
        "cyrillic",
        "iso-8859-5",
        "iso-ir-144",
        "iso8859-5",
        "iso88595",
        "iso_8859-5",
        "iso_8859-5:1988",
    ],
);
pub(crate) const ISO_8859_6: (&[&str], &[&str]) = (
    &["ISO-8859-6"],
    &[
        "arabic",
        "asmo-708",
        "csiso88596e",
        "csiso88596i",
        "csisolatinarabic",
        "ecma-114",
        "iso-8859-6",
        "iso-8859-6-e",
        "iso-8859-6-i",
        "iso-ir-127",
        "iso8859-6",
        "iso88596",
        "iso_8859-6",
        "iso_8859-6:1987",
    ],
);
pub(crate) const ISO_8859_7: (&[&str], &[&str]) = (
    &["ISO-8859-7"],
    &[
        "csisolatingreek",
        "ecma-118",
        "elot_928",
        "greek",
        "greek8",
        "iso-8859-7",
        "iso-ir-126",
        "iso8859-7",
        "iso88597",
        "iso_8859-7",
        "iso_8859-7:1987",
        "sun_eu_greek",
    ],
);
/// Visual order; no directionality remapping is done.
pub(crate) const ISO_8859_8: (&[&str], &[&str]) = (
    &["ISO-8859-8"],
    &[
        "csiso88598e",
        "csisolatinhebrew",
        "hebrew",
        "iso-8859-8",
        "iso-8859-8-e",
        "iso-ir-138",
        "iso8859-8",
        "iso88598",
        "iso_8859-8",
        "iso_8859-8:1988",
        "visual",
    ],
);
pub(crate) const ISO_8859_8_I: (&[&str], &[&str]) = (
    &["ISO-8859-8-I", "ISO-8859-8"],
    &["csiso88598i", "iso-8859-8-i", "logical"],
);
pub(crate) const KOI8_R: (&[&str], &[&str]) =
    (&["KOI8-R"], &["cskoi8r", "koi", "koi8", "koi8-r", "koi8_r"]);
pub(crate) const KOI8_U: (&[&str], &[&str]) = (&["KOI8-U"], &["koi8-ru", "koi8-u"]);
pub(crate) const SHIFT_JIS: (&[&str], &[&str]) = (
    &["Shift_JIS"],
    &[
        "csshiftjis",
        "ms932",
        "ms_kanji",
        "shift-jis",
        "shift_jis",
        "sjis",
        "windows-31j",
        "x-sjis",
    ],
);
pub(crate) const UTF_16BE: (&[&str], &[&str]) = (&["UTF-16BE"], &["utf-16be"]);
/// Naked `utf-16` with no BOM is UTF-16LE per WHATWG.
pub(crate) const UTF_16LE: (&[&str], &[&str]) = (&["UTF-16LE"], &["utf-16", "utf-16le"]);
pub(crate) const UTF_8: (&[&str], &[&str]) = (&["UTF-8"], &["unicode-1-1-utf-8", "utf-8", "utf8"]);
pub(crate) const GB18030: (&[&str], &[&str]) = (&["gb18030"], &["gb18030"]);
pub(crate) const WINDOWS_1250: (&[&str], &[&str]) =
    (&["windows-1250"], &["cp1250", "windows-1250", "x-cp1250"]);
pub(crate) const WINDOWS_1251: (&[&str], &[&str]) =
    (&["windows-1251"], &["cp1251", "windows-1251", "x-cp1251"]);
pub(crate) const WINDOWS_1252: (&[&str], &[&str]) = (
    &["windows-1252"],
    &[
        "ansi_x3.4-1968",
        "ascii",
        "cp1252",
        "cp819",
        "csisolatin1",
        "ibm819",
        "iso-8859-1",
        "iso-ir-100",
        "iso8859-1",
        "iso88591",
        "iso_8859-1",
        "iso_8859-1:1987",
        "l1",
        "latin1",
        "us-ascii",
        "windows-1252",
        "x-cp1252",
    ],
);
pub(crate) const WINDOWS_1253: (&[&str], &[&str]) =
    (&["windows-1253"], &["cp1253", "windows-1253", "x-cp1253"]);
pub(crate) const WINDOWS_1254: (&[&str], &[&str]) = (
    &["windows-1254"],
    &[
        "cp1254",
        "csisolatin5",
        "iso-8859-9",
        "iso-ir-148",
        "iso8859-9",
        "iso88599",
        "iso_8859-9",
        "iso_8859-9:1989",
        "l5",
        "latin5",
        "windows-1254",
        "x-cp1254",
    ],
);
pub(crate) const WINDOWS_1255: (&[&str], &[&str]) =
    (&["windows-1255"], &["cp1255", "windows-1255", "x-cp1255"]);
pub(crate) const WINDOWS_1256: (&[&str], &[&str]) =
    (&["windows-1256"], &["cp1256", "windows-1256", "x-cp1256"]);
pub(crate) const WINDOWS_1257: (&[&str], &[&str]) =
    (&["windows-1257"], &["cp1257", "windows-1257", "x-cp1257"]);
pub(crate) const WINDOWS_1258: (&[&str], &[&str]) =
    (&["windows-1258"], &["cp1258", "windows-1258", "x-cp1258"]);
pub(crate) const WINDOWS_874: (&[&str], &[&str]) = (
    &["windows-874"],
    &[
        "dos-874",
        "iso-8859-11",
        "iso8859-11",
        "iso885911",
        "tis-620",
        "windows-874",
    ],
);
pub(crate) const MAC_CYRILLIC: (&[&str], &[&str]) =
    (&["x-MacCyrillic"], &["x-mac-cyrillic", "x-mac-ukrainian"]);
pub(crate) const MAC_ROMAN: (&[&str], &[&str]) = (
    &["x-MacRoman"],
    &["csmacintosh", "mac", "macintosh", "x-mac-roman"],
);

/// `buildTable()`'s entries, in Java's order (a later `put` of a label
/// wins).
const TABLE: LabelTable = &[
    BIG5,
    EUC_JP,
    EUC_KR,
    MS949,
    GBK,
    IBM866,
    ISO_2022_JP,
    ISO_8859_13,
    ISO_8859_15,
    ISO_8859_2,
    ISO_8859_3,
    ISO_8859_4,
    ISO_8859_5,
    ISO_8859_6,
    ISO_8859_7,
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
    // x-user-defined is a browser-only passthrough: windows-1252
    (&["windows-1252"], &["x-user-defined"]),
];

static CHARSETS_BY_LABEL: LazyLock<HashMap<&'static str, Charset>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    for (names, labels) in TABLE {
        // a charset the JDK lacks is left out
        if let Some(cs) = first_charset(names) {
            for label in *labels {
                m.insert(*label, cs);
            }
        }
    }
    m
});

/// `resolve(label)`: the charset a label names, `None` when it is not in
/// the table (callers then try `Charset.forName`).
pub(crate) fn resolve(label: &str) -> Option<Charset> {
    CHARSETS_BY_LABEL
        .get(java_trim(label).to_lowercase().as_str())
        .copied()
}

/// `String.trim()`: strips chars up to U+0020 from both ends.
pub(crate) fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}
