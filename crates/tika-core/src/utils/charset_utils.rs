// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.CharsetUtils`: tolerant charset-name
//! lookup.
//!
//! ICU4J's `CharsetICU` is not on tika-core's classpath, so Java's ICU
//! hooks never run there; the port has none.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::java::nio::charset::{Charset, CharsetError};
use crate::java::regex::JavaRegex;

static CHARSET_NAME_PATTERN: LazyLock<JavaRegex> =
    LazyLock::new(|| JavaRegex::new("[ \\\"]*([^ >,;\\\"]+).*").expect("valid"));
static ISO_NAME_PATTERN: LazyLock<JavaRegex> =
    LazyLock::new(|| JavaRegex::new(".*8859-(\\d+)").expect("valid"));
static CP_NAME_PATTERN: LazyLock<JavaRegex> =
    LazyLock::new(|| JavaRegex::new("cp-(\\d+)").expect("valid"));
static WIN_NAME_PATTERN: LazyLock<JavaRegex> =
    LazyLock::new(|| JavaRegex::new("win-?(\\d+)").expect("valid"));

/// `COMMON_CHARSETS`: lower-cased names and aliases of the common
/// charsets, plus a few common typos.
static COMMON_CHARSETS: LazyLock<HashMap<String, Charset>> = LazyLock::new(|| {
    let mut common = HashMap::new();
    for name in [
        "Big5",
        "EUC-JP",
        "EUC-KR",
        "x-EUC-TW",
        "GB18030",
        "IBM855",
        "IBM866",
        "ISO-2022-CN",
        "ISO-2022-JP",
        "ISO-2022-KR",
        "ISO-8859-1",
        "ISO-8859-2",
        "ISO-8859-3",
        "ISO-8859-4",
        "ISO-8859-5",
        "ISO-8859-6",
        "ISO-8859-7",
        "ISO-8859-8",
        "ISO-8859-9",
        "ISO-8859-11",
        "ISO-8859-13",
        "ISO-8859-15",
        "KOI8-R",
        "x-MacCyrillic",
        "SHIFT_JIS",
        "UTF-8",
        "UTF-16BE",
        "UTF-16LE",
        "windows-1251",
        "windows-1252",
        "windows-1253",
        "windows-1255",
    ] {
        // Java ignores a name its JDK lacks
        if let Ok(charset) = Charset::for_name(name) {
            common.insert(name.to_lowercase(), charset);
            for alias in charset.aliases() {
                common.insert(alias.to_lowercase(), charset);
            }
        }
    }
    // common aliases and typos not in the standard definitions
    for (typo, name) in [
        ("iso-8851-1", "iso-8859-1"),
        ("windows", "windows-1252"),
        ("koi8r", "koi8-r"),
    ] {
        if let Some(&charset) = common.get(name) {
            common.insert(typo.to_string(), charset);
        }
    }
    common
});

/// `isSupported(charsetName)`: whether the JDK has the charset, without
/// failing: `false` for `None` or an illegal name. The name is taken as
/// it is (not [`clean`]ed).
pub fn is_supported(charset_name: Option<&str>) -> bool {
    charset_name.is_some_and(|n| Charset::is_supported(n).unwrap_or(false))
}

/// `clean(charsetName)`: the canonical name of the charset [`for_name`]
/// finds; `None` when it finds none.
pub fn clean(charset_name: Option<&str>) -> Option<String> {
    for_name(charset_name).ok().map(|c| c.name().to_string())
}

/// Why [`for_name`] found no charset: Java's `IllegalArgumentException`
/// family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForNameError {
    /// `null`: a bare `IllegalArgumentException`.
    Null,
    /// `IllegalCharsetNameException` or `UnsupportedCharsetException`.
    Charset(CharsetError),
}

impl From<CharsetError> for ForNameError {
    fn from(e: CharsetError) -> Self {
        ForNameError::Charset(e)
    }
}

/// `forName(name)`: the charset, after removing cruft around the name
/// (quotes, leading spaces, anything from a space, `>`, `,` or `;` on)
/// and mending common misspellings: `iso 8859-x`-likes, `cp-NNN`,
/// `winNNN`/`win-NNN`. `none` and `no` are illegal names.
pub fn for_name(name: Option<&str>) -> Result<Charset, ForNameError> {
    let name = name.ok_or(ForNameError::Null)?;
    let Some(m) = CHARSET_NAME_PATTERN.matches_captures(name) else {
        return Err(CharsetError::IllegalCharsetName(name.to_string()).into());
    };
    let mut name = m.group(1).expect("group 1").to_string();
    // Java: toLowerCase(Locale.ENGLISH)
    let lower = name.to_lowercase();
    if let Some(&charset) = COMMON_CHARSETS.get(&lower) {
        return Ok(charset);
    }
    if lower == "none" || lower == "no" {
        return Err(CharsetError::IllegalCharsetName(name).into());
    }
    let mended = if let Some(iso) = ISO_NAME_PATTERN.matches_captures(&lower) {
        Some(format!("iso-8859-{}", iso.group(1).expect("group 1")))
    } else if let Some(cp) = CP_NAME_PATTERN.matches_captures(&lower) {
        Some(format!("cp{}", cp.group(1).expect("group 1")))
    } else {
        WIN_NAME_PATTERN
            .matches_captures(&lower)
            .map(|win| format!("windows-{}", win.group(1).expect("group 1")))
    };
    if let Some(mended) = mended {
        if let Some(&charset) = COMMON_CHARSETS.get(&mended) {
            return Ok(charset);
        }
        // Java goes on with the mended name
        name = mended;
    }
    Ok(Charset::for_name(&name)?)
}
