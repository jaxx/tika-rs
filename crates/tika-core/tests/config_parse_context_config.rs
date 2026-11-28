// SPDX-License-Identifier: Apache-2.0

//! `ParseContextConfigTest`: as Java's tika-core tests, without a config
//! reader (tika-serialization) available.

use tika_core::config::parse_context_config::{
    get_config, has_config, is_config_deserializer_available,
};
use tika_core::parser::ParseContext;

#[derive(Debug, Clone, PartialEq)]
struct TestConfig {
    name: String,
}

fn my_default() -> TestConfig {
    TestConfig {
        name: "my-default".to_string(),
    }
}

// Java: ParseContextConfigTest#testNoJsonConfig
#[test]
fn test_no_json_config() {
    let context = ParseContext::new();
    let result = get_config(Some(&context), "test-parser", Some(my_default())).unwrap();
    assert_eq!(Some(my_default()), result);
}

// Java: ParseContextConfigTest#testNullContext
#[test]
fn test_null_context() {
    let result = get_config(None, "test-parser", Some(my_default())).unwrap();
    assert_eq!(Some(my_default()), result);
}

// Java: ParseContextConfigTest#testJsonConfigWithoutMatchingKey
#[test]
fn test_json_config_without_matching_key() {
    let mut context = ParseContext::new();
    context.set_json_config_str("other-parser", Some(r#"{"name":"other"}"#), true);
    // No config for "test-parser", should return default
    let result = get_config(Some(&context), "test-parser", Some(my_default())).unwrap();
    assert_eq!(Some(my_default()), result);
}

// Java: ParseContextConfigTest#testHasConfigTrue
#[test]
fn test_has_config_true() {
    let mut context = ParseContext::new();
    context.set_json_config_str("test-parser", Some(r#"{"name":"test"}"#), true);
    assert!(has_config(Some(&context), "test-parser"));
}

// Java: ParseContextConfigTest#testHasConfigFalse
#[test]
fn test_has_config_false() {
    let mut context = ParseContext::new();
    context.set_json_config_str("other-parser", Some(r#"{"name":"test"}"#), true);
    assert!(!has_config(Some(&context), "test-parser"));
}

// Java: ParseContextConfigTest#testHasConfigNoJsonConfigs
#[test]
fn test_has_config_no_json_configs() {
    assert!(!has_config(Some(&ParseContext::new()), "test-parser"));
}

// Java: ParseContextConfigTest#testHasConfigNullContext
#[test]
fn test_has_config_null_context() {
    assert!(!has_config(None, "test-parser"));
}

// Java: ParseContextConfigTest#testIsConfigDeserializerAvailable
#[test]
fn test_is_config_deserializer_available() {
    // false in tika-core, as in Java's tika-core tests
    assert!(!is_config_deserializer_available());
}

#[test]
fn json_for_the_key_without_a_reader_is_a_config_error() {
    let mut context = ParseContext::new();
    context.set_json_config_str("test-parser", Some("{}"), true);
    let e = get_config(Some(&context), "test-parser", Some(my_default())).unwrap_err();
    assert!(matches!(e, tika_core::error::TikaError::Config { .. }));
    assert!(
        e.to_string()
            .starts_with("ParseContext contains JSON configuration for 'test-parser'")
    );
}

#[test]
fn type_keyed_override_and_resolved_cache() {
    let mut context = ParseContext::new();
    context.set(Some(TestConfig {
        name: "set".to_string(),
    }));
    let result = get_config(Some(&context), "test-parser", Some(my_default())).unwrap();
    assert_eq!("set", result.unwrap().name);
    // the per-key resolved config wins, even with JSON present
    context.set_resolved_config(
        "test-parser",
        Some(std::sync::Arc::new(TestConfig {
            name: "resolved".to_string(),
        })),
    );
    context.set_json_config_str("test-parser", Some("{}"), true);
    let result = get_config(Some(&context), "test-parser", Some(my_default())).unwrap();
    assert_eq!("resolved", result.unwrap().name);
}
