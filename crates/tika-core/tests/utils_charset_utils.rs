// SPDX-License-Identifier: Apache-2.0

//! `CharsetUtilsTest`, plus the JDK charset names it rests on.

use tika_core::java::nio::charset::{Charset, CharsetError};
use tika_core::utils::charset_utils::{self, ForNameError, clean, is_supported};

// Java: CharsetUtilsTest#testInvalidCharset
#[test]
fn test_invalid_charset() {
    assert!(!is_supported(Some(" utf-8")));
    assert!(!is_supported(Some("my charset name")));
    assert!(!is_supported(Some("charset1; charset2")));
    assert!(!is_supported(None));
    assert!(!is_supported(Some("")));
}

// Java: CharsetUtilsTest#testValidCharset
#[test]
fn test_valid_charset() {
    assert!(is_supported(Some("UTF-8")));
    assert!(!is_supported(Some("bogus")));
}

// Java: CharsetUtilsTest#testCleaningCharsetName
#[test]
fn test_cleaning_charset_name() {
    assert_eq!(Some("UTF-8".to_string()), clean(Some("utf-8")));
    assert_eq!(None, clean(Some("")));
    assert_eq!(None, clean(None));
    assert_eq!(Some("US-ASCII".to_string()), clean(Some(" us-ascii  ")));
    assert_eq!(Some("UTF-8".to_string()), clean(Some("\"utf-8\"")));
    assert_eq!(
        Some("ISO-8859-1".to_string()),
        clean(Some("ISO-8859-1, latin1"))
    );
}

// Java: CharsetUtilsTest#testFunkyNames
#[test]
fn test_funky_names() {
    let clean = |n: &str| clean(Some(n));
    assert_eq!(None, clean("none"));
    assert_eq!(None, clean("no"));
    assert_eq!(Some("UTF-8".to_string()), clean("utf-8>"));
    assert_eq!(Some("ISO-8859-1".to_string()), clean("iso-8851-1"));
    assert_eq!(Some("ISO-8859-15".to_string()), clean("8859-15"));
    assert_eq!(Some("windows-1251".to_string()), clean("cp-1251"));
    assert_eq!(Some("windows-1251".to_string()), clean("win1251"));
    assert_eq!(Some("windows-1251".to_string()), clean("WIN-1251"));
    assert_eq!(Some("windows-1251".to_string()), clean("win-1251"));
    assert_eq!(Some("windows-1252".to_string()), clean("Windows"));
    assert_eq!(Some("KOI8-R".to_string()), clean("koi8r"));
}

#[test]
fn for_name_errors_and_fallthrough() {
    assert_eq!(Err(ForNameError::Null), charset_utils::for_name(None));
    // the name as given, not lower-cased
    assert_eq!(
        Err(ForNameError::Charset(CharsetError::IllegalCharsetName(
            "None".to_string()
        ))),
        charset_utils::for_name(Some("None"))
    );
    assert_eq!(
        Err(ForNameError::Charset(CharsetError::UnsupportedCharset(
            "bogus".to_string()
        ))),
        charset_utils::for_name(Some("bogus"))
    );
    // not a common charset: the JDK's own lookup, by alias
    assert_eq!("Big5-HKSCS", clean(Some("big5hk")).unwrap());
    // a mended name outside the common ones goes on to the JDK
    assert_eq!("IBM437", clean(Some("cp-437")).unwrap());
    assert_eq!("ISO-8859-16", clean(Some("iso8859-16")).unwrap());
    // only up to the first space is the name
    assert_eq!(None, clean(Some("latin 8859-16")));
    // Java's `.` does not match a line break
    assert_eq!(None, clean(Some("utf-8;\nx")));
}

#[test]
fn jdk_charset_names() {
    assert_eq!(173, Charset::available_charsets().count());
    let utf8 = Charset::for_name("utf8").unwrap();
    assert_eq!("UTF-8", utf8.name());
    assert_eq!(&["UTF8", "unicode-1-1-utf-8"], utf8.aliases());
    assert_eq!(Ok(true), Charset::is_supported("LATIN1"));
    assert_eq!(Ok(false), Charset::is_supported("x-nonesuch"));
    for illegal in ["", "-utf8", "utf 8", "ütf8"] {
        assert_eq!(
            Err(CharsetError::IllegalCharsetName(illegal.to_string())),
            Charset::is_supported(illegal)
        );
    }
}
