// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.CharsetSupersets`: the charset to
//! decode a detected charset with. Content-Type and the detected encoding
//! report the detected charset; the stream decodes as its superset,
//! recorded in `tk:decoded-charset`.
//!
//! The two browser patches (`x-Big5-HKSCS-WHATWG`, `x-eucJP-Open-WHATWG`,
//! Java's `PatchedCharset`s) are [`Charset::patched`] charsets, which
//! decode with the WHATWG decoders themselves (see
//! [`decoder`](crate::java::nio::decoder)); Java reaches the same text by
//! patching the JDK's decoders with `x-Big5-HKSCS-WHATWG.tsv` and
//! `x-eucJP-Open-WHATWG.tsv`, which are not needed here.

use crate::java::nio::charset::Charset;

/// `SUPERSET_MAP`: detected canonical name → the JDK superset's, before
/// the browser patch.
pub const SUPERSET_MAP: &[(&str, &str)] = &[
    ("EUC-KR", "x-windows-949"),
    ("Big5", "Big5-HKSCS"),
    ("GB2312", "GB18030"),
    ("GBK", "GB18030"),
    ("Shift_JIS", "windows-31j"),
    ("EUC-JP", "x-eucJP-Open"),
    ("ISO-2022-JP", "x-windows-50221"),
    ("ISO-8859-1", "windows-1252"),
    ("ISO-8859-9", "windows-1254"),
    ("TIS-620", "x-windows-874"),
    ("x-iso-8859-11", "x-windows-874"),
];

/// The browser patches, by the JDK charset they patch.
const PATCHED: &[(&str, &str)] = &[
    ("Big5-HKSCS", "x-Big5-HKSCS-WHATWG"),
    ("x-eucJP-Open", "x-eucJP-Open-WHATWG"),
];

fn jdk_superset_of(detected: Charset) -> Option<Charset> {
    let (_, superset) = SUPERSET_MAP
        .iter()
        .find(|(name, _)| *name == detected.name())?;
    Charset::for_name(superset).ok()
}

/// `supersetOf(detected)`: the charset to decode `detected` with, or
/// `None` when it has no superset. A browser-patched form wins.
pub fn superset_of(detected: Option<Charset>) -> Option<Charset> {
    let detected = detected?;
    let jdk = jdk_superset_of(detected);
    let base = jdk.unwrap_or(detected).name();
    let patched = PATCHED
        .iter()
        .find(|(b, _)| *b == base)
        .and_then(|(_, p)| Charset::patched(p));
    patched.or(jdk)
}

/// `jdkDecodeAs(detected)`: as [`decode_as`], without the browser patch,
/// so always a charset [`Charset::for_name`] resolves.
pub fn jdk_decode_as(detected: Charset) -> Charset {
    jdk_superset_of(detected).unwrap_or(detected)
}

/// `patched()`: the browser-patched charsets.
pub fn patched() -> Vec<Charset> {
    PATCHED
        .iter()
        .filter_map(|(_, p)| Charset::patched(p))
        .collect()
}

/// `jdkCharset(decodeAs)`: the charset itself, or the JDK base of a
/// browser-patched one.
pub fn jdk_charset(decode_as: Charset) -> Charset {
    decode_as.jdk_charset()
}

/// `decodeAs(detected)`: the superset of `detected` if there is one,
/// else `detected`.
pub fn decode_as(detected: Charset) -> Charset {
    superset_of(Some(detected)).unwrap_or(detected)
}
