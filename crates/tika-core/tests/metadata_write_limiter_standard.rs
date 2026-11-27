// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-serialization/src/test/java/org/apache/tika/metadata/writelimiter/StandardMetadataLimiterTest.java`
//! (the test lives in tika-serialization only because some methods need the
//! config loader).
//!
//! Pending later phases (config loader + mock parser):
//! `testMetadataFactoryConfig`, `testMetadataFactoryFieldsConfig`, `testExclude`.
//! n/a: `testNullKeys` (no null keys in Rust).

mod common;

use std::collections::HashSet;

use common::panic_msg;
use tika_core::metadata::write_limiter::{StandardMetadataLimiter, StandardMetadataLimiterFactory};
use tika_core::metadata::{
    Metadata, MetadataWriteLimiterFactory, http_headers, office_open_xml_extended as ooxml,
    tika_core_properties as tcp,
};
use tika_core::mime::{MediaType, MediaTypeRegistry};

fn assert_truncated(m: &Metadata) {
    assert_eq!(Some("true"), m.get(&tcp::TRUNCATED_METADATA));
}

fn filter(
    max_key_size: i32,
    max_field_size: i32,
    max_total_bytes: i32,
    max_values_per_field: i32,
    include_empty: bool,
) -> Metadata {
    Metadata::with_limiter(Box::new(StandardMetadataLimiter::new(
        max_key_size,
        max_field_size,
        max_total_bytes,
        max_values_per_field,
        HashSet::new(),
        HashSet::new(),
        include_empty,
    )))
}

// Java: StandardMetadataLimiterTest#testKeySizeFilter
#[test]
fn test_key_size_filter() {
    let mut m = filter(10, 1000, 10000, 100, true);
    // must-add keys are not truncated
    m.add(&tcp::TIKA_PARSED_BY, "some-long-parser1");
    m.add(&tcp::TIKA_PARSED_BY, "some-long-parser2");
    m.add(&tcp::TIKA_PARSED_BY, "some-long-parser3");
    assert_eq!(3, m.get_values(&tcp::TIKA_PARSED_BY).len());

    m.add(&ooxml::DOC_SECURITY_STRING, "some doc-security-string");
    // key truncated to 10 bytes in UTF-16 = 5 characters
    assert_eq!("some doc-security-string", m.get_values("exten")[0]);
    assert_truncated(&m);

    m.set(&ooxml::APP_VERSION, "some other string");
    assert_eq!("some other string", m.get_values("exten")[0]);
    assert_truncated(&m);
}

// Java: StandardMetadataLimiterTest#testAfterMaxHit
#[test]
fn test_after_max_hit() {
    let k = "dc:creator"; // 20 bytes
    // key is > maxTotalBytes, so the value isn't even added
    let mut m = filter(100, 10000, 10, 100, false);
    m.set_str(k, "ab");
    assert_eq!(1, m.names().count());
    assert_eq!(Some("true"), m.get(&tcp::TRUNCATED_METADATA));

    let mut m = filter(100, 10000, 50, 100, false);
    for _ in 0..10 {
        m.set_str(k, "abcde");
    }
    assert_eq!(1, m.names().count());
    assert_eq!("abcde", m.get_values(k)[0]);
    assert_eq!(None, m.get(&tcp::TRUNCATED_METADATA));

    m.add_str(k, "abcde"); // 40
    m.add_str(k, "abc"); // 46
    m.add_str(k, "abcde"); // only the first character is taken from this
    m.add_str(k, "abcde"); // this shouldn't even be countenanced

    assert_eq!(2, m.names().count());
    assert_eq!(m.get_values(k), ["abcde", "abcde", "abc", "a"]);
    assert_eq!(Some("true"), m.get(&tcp::TRUNCATED_METADATA));

    // a set resets the field's share of the total: truncated at 15 chars = 30 bytes
    m.set_str(k, "abcdefghijklmnopqrstuvwx");
    assert_eq!(2, m.names().count());
    assert_eq!(m.get_values(k), ["abcdefghijklmno"]);
    assert_truncated(&m);
}

// Java: StandardMetadataLimiterTest#testMinSizeForAlwaysInclude
#[test]
fn test_min_size_for_always_include() {
    let mut m = filter(100, 10, 10000, 100, true);
    let mime = get_longest_mime().to_string();
    m.set(&http_headers::CONTENT_TYPE, mime.as_str());
    assert_eq!(Some(mime.as_str()), m.get(&http_headers::CONTENT_TYPE));

    // other fields are truncated
    m.set_str("dc:title", "abcdefghij");
    assert_eq!(Some("abcde"), m.get("dc:title"));
    assert_truncated(&m);
}

/// The first longest type of the default registry (Java walks a
/// `HashSet`; here the set is sorted, so ties may resolve differently).
fn get_longest_mime() -> MediaType {
    let registry = MediaTypeRegistry::get_default_registry();
    let mut longest: Option<MediaType> = None;
    for mt in registry.types() {
        if longest
            .as_ref()
            .is_none_or(|l| mt.to_string().len() > l.to_string().len())
        {
            longest = Some(mt);
        }
    }
    longest.unwrap()
}

// Java: StandardMetadataLimiterTest#testMaxFieldValues
#[test]
fn test_max_field_values() {
    let mut m = filter(100, 10000, 10000, 3, true);
    for _ in 0..10 {
        m.add(&tcp::SUBJECT, "ab");
    }
    assert_eq!(3, m.get_values(&tcp::SUBJECT).len());
}

// Java: StandardMetadataLimiterTest#testAddOrder
#[test]
fn test_add_order() {
    let mut m = filter(100, 1000, 100000, 10, true);
    m.add_str("test", "foo");
    m.add_str("test", "bar");
    m.add_str("test", "baz");
    assert_eq!(m.get_values("test"), ["foo", "bar", "baz"]);
}

// Java: StandardMetadataLimiterTest#testNullValues
#[test]
fn test_null_values() {
    let mut m = filter(100, 1000, 100000, 10, true);
    m.set_str("test", "foo");
    m.set_str("test", None);
    assert_eq!(0, m.names().count());
    assert_eq!(None, m.get("test"));

    // now test adding
    let mut m = filter(100, 1000, 100000, 10, true);
    m.add_str("test", "foo");
    m.add_str("test", None);
    assert_eq!(m.get_values("test"), ["foo"]);

    // now check when empty not allowed
    let mut m = filter(100, 1000, 100000, 10, false);
    m.set_str("test", "foo");
    assert_eq!(1, m.names().count());
    assert_eq!(Some("foo"), m.get("test"));
    m.set_str("test", None);
    assert_eq!(0, m.names().count());
    assert_eq!(None, m.get("test"));
    m.add_str("test", "foo");
    m.add_str("test", None);
    assert_eq!(1, m.names().count());
    assert_eq!(1, m.get_values("test").len());
}

// Java: StandardMetadataLimiterTest#testEmbeddedExceptionAddRetainsAllValues
#[test]
fn test_embedded_exception_add_retains_all_values() {
    let mut m = filter(100, 10000, 10000, 100, true);
    m.add(&tcp::EMBEDDED_EXCEPTION, "exception 1");
    m.add(&tcp::EMBEDDED_EXCEPTION, "exception 2");
    m.add(&tcp::EMBEDDED_EXCEPTION, "exception 3");
    assert_eq!(
        m.get_values(&tcp::EMBEDDED_EXCEPTION),
        ["exception 1", "exception 2", "exception 3"]
    );
}

// Java: StandardMetadataLimiterTest#testEmbeddedExceptionSetStillReplaces
#[test]
fn test_embedded_exception_set_still_replaces() {
    let mut m = filter(100, 10000, 10000, 100, true);
    m.add(&tcp::EMBEDDED_EXCEPTION, "exception 1");
    m.add(&tcp::EMBEDDED_EXCEPTION, "exception 2");
    m.set(&tcp::EMBEDDED_EXCEPTION, "replacement");
    assert_eq!(m.get_values(&tcp::EMBEDDED_EXCEPTION), ["replacement"]);
}

// Java: StandardMetadataLimiterTest#testEmbeddedExceptionPerValueTruncation
#[test]
fn test_embedded_exception_per_value_truncation() {
    let mut m = filter(100, 10, 100000, 100, true);
    m.add(&tcp::EMBEDDED_EXCEPTION, "short");
    // 800 UTF-16 bytes, over the 300-byte always-field floor
    m.add(&tcp::EMBEDDED_EXCEPTION, &"x".repeat(400));
    let values = m.get_values(&tcp::EMBEDDED_EXCEPTION);
    assert_eq!(2, values.len());
    assert_eq!("short", values[0]);
    // truncated to the 300-byte floor = 150 chars
    assert_eq!(150, values[1].len());
    assert_truncated(&m);
}

// Java: StandardMetadataLimiterTest#testEmbeddedExceptionSurvivesOverBudget
#[test]
fn test_embedded_exception_survives_over_budget() {
    let mut m = filter(100, 1, 1, 100, true);
    m.add(&tcp::EMBEDDED_EXCEPTION, "e1");
    m.add(&tcp::EMBEDDED_EXCEPTION, "e2");
    m.add(&tcp::EMBEDDED_EXCEPTION, "e3");
    assert_eq!(m.get_values(&tcp::EMBEDDED_EXCEPTION), ["e1", "e2", "e3"]);
}

// Java: StandardMetadataLimiterTest#testEmbeddedExceptionAddHonorsMaxValuesPerField
#[test]
fn test_embedded_exception_add_honors_max_values_per_field() {
    let mut m = filter(100, 10000, 10000, 2, true);
    m.add(&tcp::EMBEDDED_EXCEPTION, "exception 1");
    m.add(&tcp::EMBEDDED_EXCEPTION, "exception 2");
    m.add(&tcp::EMBEDDED_EXCEPTION, "exception 3");
    assert_eq!(
        m.get_values(&tcp::EMBEDDED_EXCEPTION),
        ["exception 1", "exception 2"]
    );
    assert_truncated(&m);
}

// Java: StandardMetadataLimiterTest#testSimpleAlwaysSetFieldStillReplacesOnAdd
#[test]
fn test_simple_always_set_field_still_replaces_on_add() {
    let mut m = filter(100, 10000, 10000, 100, true);
    m.add_trusted(tcp::CONTAINER_EXCEPTION.name(), "container exception 1");
    m.add_trusted(tcp::CONTAINER_EXCEPTION.name(), "container exception 2");
    assert_eq!(
        m.get_values(&tcp::CONTAINER_EXCEPTION),
        ["container exception 2"]
    );
}

// ---- extra (not in Java) ----

#[test]
fn truncation_never_splits_a_surrogate_pair() {
    // 5 bytes allowed: "a" (2) + half of the pair → the pair is dropped whole
    let mut m = filter(100, 5, 10000, 100, true);
    m.set_str("k", "a\u{1F600}b");
    assert_eq!(Some("a"), m.get("k"));
    assert_truncated(&m);
}

#[test]
fn factory_defaults_validation_and_tightening() {
    let f = StandardMetadataLimiterFactory::new();
    assert_eq!(1024, f.max_key_size());
    assert_eq!(100 * 1024, f.max_field_size());
    assert_eq!(10 * 1024 * 1024, f.max_total_bytes());
    assert_eq!(10, f.max_values_per_field());
    assert!(!f.is_include_empty());

    let mut bad = StandardMetadataLimiterFactory::new();
    bad.set_max_values_per_field(0);
    assert_eq!(
        "maxValuesPerField must be > 0",
        panic_msg(|| bad.new_instance())
    );

    let mut loose = StandardMetadataLimiterFactory::new();
    loose.set_max_total_bytes(i32::MAX);
    loose.set_include_fields(HashSet::from(["dc:title".to_string()]));
    let mut ceiling = StandardMetadataLimiterFactory::new();
    ceiling.set_max_total_bytes(1000);
    let t = loose.tightened_to(&ceiling);
    assert_eq!(1000, t.max_total_bytes());
    assert!(t.include_fields().contains("dc:title"));
    // already within the ceiling: unchanged
    assert_eq!(ceiling, ceiling.tightened_to(&f));
    assert_eq!(
        "StandardMetadataLimiterFactory{maxKeySize=1024, maxFieldSize=102400, \
         maxTotalBytes=1000, maxValuesPerField=10, includeFields=[dc:title], \
         excludeFields=[], includeEmpty=false}",
        t.to_string()
    );
}
