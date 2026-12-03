// SPDX-License-Identifier: Apache-2.0

//! Port of `StringsConfigTest`. JSON config loading waits for `TikaLoader`:
//! the partial and full tests build the parser the JSON files describe.

use tika_parser_text::strings::{StringsConfig, StringsEncoding, StringsParser};

// Java: StringsConfigTest#testNoConfig
#[test]
fn test_no_config() {
    let config = StringsConfig::new();
    assert_eq!(
        StringsEncoding::Single7Bit,
        config.get_encoding(),
        "Invalid default encoding value"
    );
    assert_eq!(4, config.get_min_length(), "Invalid default min-len value");
    assert_eq!(
        120_000,
        config.get_timeout_millis(),
        "Invalid default timeout value"
    );
}

/// `tika-config-strings-partial.json`: `encoding` and `timeoutMillis`.
fn partial() -> StringsParser {
    let mut config = StringsConfig::new();
    config.set_encoding(StringsEncoding::value_of("BIGENDIAN_16_BIT").unwrap());
    config.set_timeout_millis(60000);
    StringsParser::with_config(config)
}

// Java: StringsConfigTest#testPartialConfig
#[test]
fn test_partial_config() {
    let p = partial();
    assert_eq!(
        StringsEncoding::Bigendian16Bit,
        p.get_default_config().get_encoding(),
        "Invalid overridden encoding value"
    );
    assert_eq!(
        4,
        p.get_default_config().get_min_length(),
        "Invalid default min-len value"
    );
    assert_eq!(
        60_000,
        p.get_default_config().get_timeout_millis(),
        "Invalid overridden timeout value"
    );
}

// Java: StringsConfigTest#testFullConfig
#[test]
fn test_full_config() {
    // tika-config-strings-full.json: minLength 3 as well
    let mut config = partial().get_default_config().clone();
    config.set_min_length(3);
    let p = StringsParser::with_config(config);
    assert_eq!(
        StringsEncoding::Bigendian16Bit,
        p.get_default_config().get_encoding(),
        "Invalid overridden encoding value"
    );
    assert_eq!(
        3,
        p.get_default_config().get_min_length(),
        "Invalid overridden min-len value"
    );
    assert_eq!(
        60_000,
        p.get_default_config().get_timeout_millis(),
        "Invalid overridden timeout value"
    );
}

// Java: StringsConfigTest#testValidateEconding
#[test]
#[should_panic(expected = "Invalid minimum length")]
fn test_validate_econding() {
    StringsConfig::new().set_min_length(0);
}

/// The encodings' `-e` letters and descriptions, and the strings path's
/// trailing separator.
#[test]
fn encodings_and_paths() {
    let all = [
        ("SINGLE_7_BIT", 's', "single-7-bit-byte"),
        ("SINGLE_8_BIT", 'S', "single-8-bit-byte"),
        ("BIGENDIAN_16_BIT", 'b', "16-bit bigendian"),
        ("LITTLEENDIAN_16_BIT", 'l', "16-bit littleendian"),
        ("BIGENDIAN_32_BIT", 'B', "32-bit bigendian"),
        ("LITTLEENDIAN_32_BIT", 'L', "32-bit littleendian"),
    ];
    for (name, letter, description) in all {
        let e = StringsEncoding::value_of(name).unwrap();
        assert_eq!(letter, e.get());
        assert_eq!(description, e.to_string());
    }
    assert_eq!(None, StringsEncoding::value_of("single_7_bit"));
    let mut config = StringsConfig::new();
    config.set_strings_path("bin");
    assert_eq!(
        format!("bin{}", std::path::MAIN_SEPARATOR),
        config.get_strings_path()
    );
    config.set_strings_path("");
    assert_eq!("", config.get_strings_path());
}
