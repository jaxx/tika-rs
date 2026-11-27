// SPDX-License-Identifier: Apache-2.0

//! Port of the `Metadata` tests in `tika-core/src/test/java/org/apache/tika/metadata/`:
//! `TestMetadata`, `MetadataInternalKeyGuardTest`, `MetadataKeyPrefixRouteTest`,
//! `MetadataPutAllTest`, `MetadataTypedAccessorsTest`.

mod common;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use common::{panic_msg, unique};
use tika_core::java::time::Instant;
use tika_core::metadata::MetadataWriteLimiterFactory;
use tika_core::metadata::write_limiter::StandardMetadataLimiterFactory;
use tika_core::metadata::{
    KeyPrefix, Metadata, MetadataData, MetadataWriteLimiter, Property, dublin_core, tiff,
    tika_core_properties as tcp, xmpdm,
};
use tika_core::utils::date_utils;

const CONTENTTYPE: &str = "contenttype";

fn hash_of(m: &Metadata) -> u64 {
    let mut h = DefaultHasher::new();
    m.hash(&mut h);
    h.finish()
}

// ---- TestMetadata ----

// Java: TestMetadata#testAdd
#[test]
fn test_add() {
    let mut meta = Metadata::new();
    assert!(meta.get_values(CONTENTTYPE).is_empty());
    meta.add_str(CONTENTTYPE, "value1");
    assert_eq!(meta.get_values(CONTENTTYPE), ["value1"]);
    meta.add_str(CONTENTTYPE, "value2");
    assert_eq!(meta.get_values(CONTENTTYPE), ["value1", "value2"]);
    meta.add_str(CONTENTTYPE, "value1");
    assert_eq!(meta.get_values(CONTENTTYPE), ["value1", "value2", "value1"]);

    let non_multi_valued = Property::internal_text(&format!("nonMultiValued{}", unique()));
    meta.add(&non_multi_valued, "value1");
    panic_msg(|| meta.add(&non_multi_valued, "value2"));
}

// Java: TestMetadata#testSet
#[test]
fn test_set() {
    let mut meta = Metadata::new();
    assert!(meta.get_values(CONTENTTYPE).is_empty());
    meta.set_str(CONTENTTYPE, "value1");
    assert_eq!(meta.get_values(CONTENTTYPE), ["value1"]);
    meta.set_str(CONTENTTYPE, "value2");
    assert_eq!(meta.get_values(CONTENTTYPE), ["value2"]);
    meta.set_str(CONTENTTYPE, "new value 1");
    meta.add_str("contenttype", "new value 2");
    assert_eq!(meta.get_values(CONTENTTYPE), ["new value 1", "new value 2"]);
}

// Java: TestMetadata#testGet
#[test]
fn test_get() {
    let mut meta = Metadata::new();
    assert_eq!(None, meta.get("a-name"));
    meta.add_str("a-name", "value-1");
    assert_eq!(Some("value-1"), meta.get("a-name"));
    meta.add_str("a-name", "value-2");
    assert_eq!(Some("value-1"), meta.get("a-name"));
}

// Java: TestMetadata#testIsMultiValued
#[test]
fn test_is_multi_valued() {
    let mut meta = Metadata::new();
    assert!(!meta.is_multi_valued("key"));
    meta.add_str("key", "value1");
    assert!(!meta.is_multi_valued("key"));
    meta.add_str("key", "value2");
    assert!(meta.is_multi_valued("key"));
}

// Java: TestMetadata#testNames
#[test]
fn test_names() {
    let mut meta = Metadata::new();
    assert_eq!(0, meta.names().count());
    meta.add_str("name-one", "value");
    assert_eq!(meta.names().collect::<Vec<_>>(), ["name-one"]);
    meta.add_str("name-two", "value");
    assert_eq!(2, meta.names().count());
}

// Java: TestMetadata#testRemove
#[test]
fn test_remove() {
    let mut meta = Metadata::new();
    meta.remove("name-one");
    assert_eq!(0, meta.len());
    meta.add_str("name-one", "value-1.1");
    meta.add_str("name-one", "value-1.2");
    meta.add_str("name-two", "value-2.2");
    assert_eq!(2, meta.len());
    assert!(meta.get("name-one").is_some());
    assert!(meta.get("name-two").is_some());
    meta.remove("name-one");
    assert_eq!(1, meta.len());
    assert!(meta.get("name-one").is_none());
    assert!(meta.get("name-two").is_some());
    meta.remove("name-two");
    assert_eq!(0, meta.len());
    assert!(meta.get("name-two").is_none());
}

// Java: TestMetadata#testObject (equals(null)/equals("String") have no Rust analogue)
#[test]
fn test_object() {
    let mut meta1 = Metadata::new();
    let mut meta2 = Metadata::new();
    assert_eq!(meta1, meta2);
    meta1.add_str("name-one", "value-1.1");
    assert_ne!(meta1, meta2);
    meta2.add_str("name-one", "value-1.1");
    assert_eq!(meta1, meta2);
    meta1.add_str("name-one", "value-1.2");
    assert_ne!(meta1, meta2);
    meta2.add_str("name-one", "value-1.2");
    assert_eq!(meta1, meta2);
    meta1.add_str("name-two", "value-2.1");
    assert_ne!(meta1, meta2);
    meta2.add_str("name-two", "value-2.1");
    assert_eq!(meta1, meta2);
    meta1.add_str("name-two", "value-2.2");
    assert_ne!(meta1, meta2);
    meta2.add_str("name-two", "value-2.x");
    assert_ne!(meta1, meta2);
}

// Java: TestMetadata#testGetSetInt
#[test]
fn test_get_set_int() {
    let mut meta = Metadata::new();
    assert_eq!(None, meta.get(&tiff::IMAGE_WIDTH));
    assert_eq!(None, meta.get_int(&tiff::IMAGE_WIDTH));

    panic_msg(|| meta.clone().set_int(&tiff::BITS_PER_SAMPLE, 1));
    panic_msg(|| meta.clone().set_int(&tcp::CREATED, 1));

    meta.set_int(&tiff::IMAGE_WIDTH, 22);
    assert_eq!(Some("22"), meta.get(&tiff::IMAGE_WIDTH));
    assert_eq!(Some(22), meta.get_int(&tiff::IMAGE_WIDTH));

    meta.set(&tiff::IMAGE_WIDTH, "INVALID");
    assert_eq!(Some("INVALID"), meta.get(&tiff::IMAGE_WIDTH));
    assert_eq!(None, meta.get_int(&tiff::IMAGE_WIDTH));

    meta.set_int(&tiff::IMAGE_WIDTH, 22);
    assert_eq!(Some(22), meta.get_int(&tiff::IMAGE_WIDTH));
    assert_eq!(None, meta.get_int(&tiff::BITS_PER_SAMPLE));
    assert_eq!(None, meta.get_int(&tcp::CREATED));
}

// Java: TestMetadata#testGetSetDate
#[test]
fn test_get_set_date() {
    let mut meta = Metadata::new();
    let hour: i64 = 60 * 60 * 1000;
    let ms = |m: &Metadata| {
        m.get_date(&tcp::CREATED)
            .map(|d| d.to_epoch_milli().unwrap())
    };

    // Isn't initially set, will get null back
    assert_eq!(None, meta.get(&tcp::CREATED));
    assert_eq!(None, meta.get_int(&tcp::CREATED));

    // Can only set as a single valued date
    panic_msg(|| Metadata::new().set_date(&tiff::BITS_PER_SAMPLE, Instant::of_epoch_milli(1000)));
    panic_msg(|| Metadata::new().set_date(&tiff::IMAGE_WIDTH, Instant::of_epoch_milli(1000)));

    // Can set it and retrieve it
    meta.set_date(&tcp::CREATED, Instant::of_epoch_milli(1000));
    assert_eq!(Some("1970-01-01T00:00:01Z"), meta.get(&tcp::CREATED));
    assert_eq!(Some(1000), ms(&meta));

    // If you save a non date value, you get null
    meta.set(&tcp::CREATED, "INVALID");
    assert_eq!(Some("INVALID"), meta.get(&tcp::CREATED));
    assert_eq!(None, meta.get_date(&tcp::CREATED));

    // If you try to retrieve a non simple date value, you get null
    meta.set_date(&tcp::CREATED, Instant::of_epoch_milli(1000));
    assert_eq!(Some(1000), ms(&meta));
    assert_eq!(None, meta.get_int(&tiff::BITS_PER_SAMPLE));
    assert_eq!(None, meta.get_int(&tcp::CREATED));

    // Our format doesn't include milliseconds
    meta.set_date(&tcp::CREATED, Instant::of_epoch_milli(1050));
    assert_eq!(Some("1970-01-01T00:00:01Z"), meta.get(&tcp::CREATED));
    assert_eq!(Some(1000), ms(&meta));

    // We can accept a number of different ISO-8601 variants
    for v in [
        "1970-01-01T00:00:01Z",
        "1970-01-01 00:00:01Z",
        "1970-01-01T01:00:01+01:00",
        "1970-01-01 01:00:01+01:00",
        "1970-01-01T12:00:01+12:00",
        "1969-12-31T12:00:01-12:00",
    ] {
        meta.set(&tcp::CREATED, v);
        assert_eq!(Some(1000), ms(&meta), "{v}");
    }

    // Dates without times, come in at midday UTC
    meta.set(&tcp::CREATED, "1970-01-01");
    assert_eq!(Some(12 * hour), ms(&meta));
    meta.set(&tcp::CREATED, "1970:01:01");
    assert_eq!(Some(12 * hour), ms(&meta));
}

// Java: TestMetadata#testGetSetDateUnspecifiedTimezone
#[test]
fn test_get_set_date_unspecified_timezone() {
    let mut meta = Metadata::new();
    meta.set(&tcp::CREATED, "1970-01-01T00:00:01");
    assert_eq!(Some("1970-01-01T00:00:01"), meta.get(&tcp::CREATED));
    meta.set(
        &tcp::CREATED,
        date_utils::format_date_unknown_timezone(Instant::of_epoch_milli(1000)).as_str(),
    );
    assert_eq!(Some("1970-01-01T00:00:01"), meta.get(&tcp::CREATED));
}

// Java: TestMetadata#testMultithreadedDates (Java formats with a per-thread
// SimpleDateFormat "yyyy-MM-dd'T'HH:mm:ss'Z'" in UTC: format_date's output)
#[test]
fn test_multithreaded_dates() {
    let threads: Vec<_> = (0..10u64)
        .map(|t| {
            std::thread::spawn(move || {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as i64;
                let mut seed = unique() ^ t;
                for _ in 0..1000 {
                    // stand-in for Random.nextInt(1000000)
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    let start = now + ((seed >> 33) % 1_000_000) as i64;
                    let mut m = Metadata::new();
                    m.set(
                        &tcp::CREATED,
                        date_utils::format_date(Instant::of_epoch_milli(start)).as_str(),
                    );
                    let got = m.get_date(&tcp::CREATED).unwrap().to_epoch_milli().unwrap();
                    assert!((start - got).abs() < 2000);
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
}

// Java: TestMetadata#testCompositeProperty
#[test]
fn test_composite_property() {
    let mut meta = Metadata::new();
    let composite = Property::composite(
        &dublin_core::DESCRIPTION,
        &[
            tcp::DESCRIPTION.clone(),
            Property::internal_text("testDescriptionAlt"),
        ],
    );
    let message = "composite description";
    meta.set(&composite, message);
    assert_eq!(Some(message), meta.get(&composite));
    assert_eq!(Some(message), meta.get(&dublin_core::DESCRIPTION));
    assert_eq!(Some(message), meta.get("testDescriptionAlt"));
}

fn three_entries(last: &str) -> Metadata {
    let mut m = Metadata::new();
    m.add_str("key", "value1");
    m.add_str("key", "value2");
    m.add_str("key2", last);
    m
}

// Java: TestMetadata#testEquals
#[test]
fn test_equals() {
    assert_eq!(three_entries("value12"), three_entries("value12"));
}

// Java: TestMetadata#testNotEquals
#[test]
fn test_not_equals() {
    assert_ne!(three_entries("value12"), three_entries("value22"));
}

// Java: TestMetadata#testEqualAndHashCode
#[test]
fn test_equal_and_hash_code() {
    let (a, b) = (three_entries("value12"), three_entries("value12"));
    assert_eq!(a, b);
    assert_eq!(hash_of(&a), hash_of(&b));
}

// Not in Java tests: equality and hash ignore key order, like Java's HashMap.
#[test]
fn equality_and_hash_ignore_insertion_order() {
    let mut a = Metadata::new();
    a.add_str("x", "1");
    a.add_str("y", "2");
    let mut b = Metadata::new();
    b.add_str("y", "2");
    b.add_str("x", "1");
    assert_eq!(a, b);
    assert_eq!(hash_of(&a), hash_of(&b));
}

// Java: TestMetadata#testToStringWithManyEntries
#[test]
fn test_to_string_with_many_entries() {
    let s = three_entries("value12").to_string();
    assert!(s.contains("key=value1"));
    assert!(s.contains("key=value2"));
    assert!(s.contains("key2=value12"));
}

// Java: TestMetadata#testToStringWithSingleEntry
#[test]
fn test_to_string_with_single_entry() {
    let mut m = Metadata::new();
    m.add_str("key", "value1");
    assert_eq!("key=value1", m.to_string());
}

// Java: TestMetadata#testValueDistinctMetadataNotEqual
#[test]
fn test_value_distinct_metadata_not_equal() {
    let mut m1 = Metadata::new();
    m1.add_str("k1", "v1");
    let mut m2 = Metadata::new();
    m2.add_str("k1", "v2");
    assert_ne!(m1, m2);
}

// Java: TestMetadata#testReservedKeyBlockedOnUntrustedMetadata
#[test]
fn test_reserved_key_blocked_on_untrusted_metadata() {
    let key = format!("{}reserved", tcp::TIKA_META_PREFIX);
    let mut m = Metadata::new();
    panic_msg(|| m.add_str(&key, "value"));
}

// Java: TestMetadata#testReservedKeyAllowedOnTrustedMetadata
#[test]
fn test_reserved_key_allowed_on_trusted_metadata() {
    let key = format!("{}reserved", tcp::TIKA_META_PREFIX);
    let mut m = Metadata::new();
    m.add_trusted(&key, "value");
    assert_eq!(Some("value"), m.get(&key));
}

#[derive(Debug, Clone)]
struct BlockingLimiter;

impl MetadataWriteLimiter for BlockingLimiter {
    fn add(&mut self, _: &str, _: Option<&str>, _: &mut MetadataData) {}
    fn set(&mut self, _: &str, _: Option<&str>, _: &mut MetadataData) {}
    fn box_clone(&self) -> Box<dyn MetadataWriteLimiter> {
        Box::new(self.clone())
    }
}

#[derive(Debug, Default)]
struct Recorded {
    set_called: bool,
    last_set_field: Option<String>,
    last_set_value: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct RecordingLimiter(Arc<Mutex<Recorded>>);

impl MetadataWriteLimiter for RecordingLimiter {
    fn add(&mut self, field: &str, value: Option<&str>, data: &mut MetadataData) {
        if let Some(v) = value {
            data.insert(field.to_string(), vec![v.to_string()]);
        }
    }
    fn set(&mut self, field: &str, value: Option<&str>, data: &mut MetadataData) {
        let mut r = self.0.lock().unwrap();
        r.set_called = true;
        r.last_set_field = Some(field.to_string());
        r.last_set_value = value.map(str::to_string);
        if let Some(v) = value {
            data.insert(field.to_string(), vec![v.to_string()]);
        }
    }
    fn box_clone(&self) -> Box<dyn MetadataWriteLimiter> {
        Box::new(self.clone())
    }
}

// Java: TestMetadata#testWriteLimiterBlocksSet
#[test]
fn test_write_limiter_blocks_set() {
    let mut m = Metadata::with_limiter(Box::new(BlockingLimiter));
    m.set_str("key", "value");
    assert_eq!(None, m.get("key"));
}

// Java: TestMetadata#testWriteLimiterInvokedOnSet
#[test]
fn test_write_limiter_invoked_on_set() {
    let limiter = RecordingLimiter::default();
    let mut m = Metadata::with_limiter(Box::new(limiter.clone()));
    m.set_str("key", "value");
    let r = limiter.0.lock().unwrap();
    assert!(r.set_called);
    assert_eq!(r.last_set_field.as_deref(), Some("key"));
    assert_eq!(r.last_set_value.as_deref(), Some("value"));
}

// Java: TestMetadata#testWriteLimiterInvokedOnSetProperty
#[test]
fn test_write_limiter_invoked_on_set_property() {
    let limiter = RecordingLimiter::default();
    let mut m = Metadata::with_limiter(Box::new(limiter.clone()));
    m.set(&tcp::TITLE, "title");
    let r = limiter.0.lock().unwrap();
    assert!(r.set_called);
    assert_eq!(r.last_set_field.as_deref(), Some(tcp::TITLE.name()));
    assert_eq!(r.last_set_value.as_deref(), Some("title"));
}

// ---- MetadataInternalKeyGuardTest ----

// Java: MetadataInternalKeyGuardTest#testLegacyXTikaPrefixStaysReserved
#[test]
fn test_legacy_x_tika_prefix_stays_reserved() {
    let key = format!("{}Parsed-By", tcp::LEGACY_TIKA_META_PREFIX);
    let mut m = Metadata::new();
    let msg = panic_msg(|| m.add_str(&key, "org.evil.FakeParser"));
    assert!(msg.contains(&key), "{msg}");
    assert_eq!(None, Metadata::new().get(&key));
}

// Java: MetadataInternalKeyGuardTest#testStringWriteToInternalKeyThrows
#[test]
fn test_string_write_to_internal_key_throws() {
    let mut m = Metadata::new();
    panic_msg(|| m.set_str(tcp::TIKA_CONTENT.name(), "injected"));
    assert_eq!(None, m.get(&tcp::TIKA_CONTENT));
}

// Java: MetadataInternalKeyGuardTest#testStringAddToInternalMultiValueKeyThrows
#[test]
fn test_string_add_to_internal_multi_value_key_throws() {
    let mut m = Metadata::new();
    panic_msg(|| m.add_str(tcp::TIKA_PARSED_BY.name(), "org.evil.FakeParser"));
    assert!(m.get_values(&tcp::TIKA_PARSED_BY).is_empty());
}

// Java: MetadataInternalKeyGuardTest#testStringWriteCannotOverwriteTrustedInternalValue
#[test]
fn test_string_write_cannot_overwrite_trusted_internal_value() {
    let mut m = Metadata::new();
    m.set(&tcp::TIKA_CONTENT, "trusted");
    panic_msg(|| m.set_str(tcp::TIKA_CONTENT.name(), "injected"));
    assert_eq!(Some("trusted"), m.get(&tcp::TIKA_CONTENT));
}

// Java: MetadataInternalKeyGuardTest#testReservedKeyThrowMessageNamesTheRemedies
#[test]
fn test_reserved_key_throw_message_names_the_remedies() {
    let msg = panic_msg(|| Metadata::new().set_str("tk:content", "x"));
    assert!(msg.contains("putAll"));
    assert!(msg.contains("KeyPrefix"));
    assert!(msg.contains("setTrusted"));
}

// Java: MetadataInternalKeyGuardTest#testPropertyWriteToInternalKeyStillWorks
#[test]
fn test_property_write_to_internal_key_still_works() {
    let mut m = Metadata::new();
    m.set(&tcp::TIKA_CONTENT, "legit");
    assert_eq!(Some("legit"), m.get(&tcp::TIKA_CONTENT));
    m.add(&tcp::TIKA_PARSED_BY, "p1");
    m.add(&tcp::TIKA_PARSED_BY, "p2");
    assert_eq!(m.get_values(&tcp::TIKA_PARSED_BY), ["p1", "p2"]);
}

// Java: MetadataInternalKeyGuardTest#testNonReservedStringKeysAreUnaffected
#[test]
fn test_non_reserved_string_keys_are_unaffected() {
    let mut m = Metadata::new();
    m.set_str("my:customKey", "value");
    assert_eq!(Some("value"), m.get("my:customKey"));
    m.set_str(tcp::DESCRIPTION.name(), "hello");
    assert_eq!(Some("hello"), m.get(&tcp::DESCRIPTION));
}

// Java: MetadataInternalKeyGuardTest#testNullNameDoesNotThrow — no null names in Rust.

// Java: MetadataInternalKeyGuardTest#testSetNullValueOnReservedKeyRemovesRatherThanThrows
#[test]
fn test_set_null_value_on_reserved_key_removes_rather_than_throws() {
    let mut m = Metadata::new();
    m.set_trusted(tcp::TIKA_CONTENT.name(), "trusted");
    m.set_str(tcp::TIKA_CONTENT.name(), None);
    assert_eq!(None, m.get(&tcp::TIKA_CONTENT));
}

// Java: MetadataInternalKeyGuardTest#testReconstructPreservesRegisteredReservedKey
#[test]
fn test_reconstruct_preserves_registered_reserved_key() {
    let mut m = Metadata::new();
    m.reconstruct(tcp::TIKA_CONTENT.name(), "the content", false);
    assert_eq!(Some("the content"), m.get(&tcp::TIKA_CONTENT));
    m.reconstruct(tcp::TIKA_PARSED_BY.name(), "p1", true);
    m.reconstruct(tcp::TIKA_PARSED_BY.name(), "p2", true);
    assert_eq!(m.get_values(&tcp::TIKA_PARSED_BY), ["p1", "p2"]);
}

// Java: MetadataInternalKeyGuardTest#testReconstructPreservesUnregisteredReservedKey
#[test]
fn test_reconstruct_preserves_unregistered_reserved_key() {
    let mut m = Metadata::new();
    let unregistered = format!("{}noSuchRegisteredProperty", tcp::TIKA_META_PREFIX);
    assert!(Property::get(&unregistered).is_none());
    panic_msg(|| m.set_str(&unregistered, "thrown"));
    assert_eq!(None, m.get(&unregistered));
    m.reconstruct(&unregistered, "kept", false);
    assert_eq!(Some("kept"), m.get(&unregistered));
    m.reconstruct(&unregistered, "kept2", true);
    assert_eq!(m.get_values(&unregistered), ["kept", "kept2"]);
}

// Java: MetadataInternalKeyGuardTest#testTrustedWriteBypassesGuard
#[test]
fn test_trusted_write_bypasses_guard() {
    let mut m = Metadata::new();
    m.set_trusted(tcp::TIKA_CONTENT.name(), "trusted");
    assert_eq!(Some("trusted"), m.get(&tcp::TIKA_CONTENT));
    panic_msg(|| m.set_str(tcp::TIKA_CONTENT.name(), "blocked"));
    assert_eq!(Some("trusted"), m.get(&tcp::TIKA_CONTENT));
}

// Java: MetadataInternalKeyGuardTest#testTrustedAddBypassesGuard
#[test]
fn test_trusted_add_bypasses_guard() {
    let mut m = Metadata::new();
    m.add_trusted(tcp::TIKA_PARSED_BY.name(), "p1");
    m.add_trusted(tcp::TIKA_PARSED_BY.name(), "p2");
    assert_eq!(m.get_values(&tcp::TIKA_PARSED_BY), ["p1", "p2"]);
}

// Java: MetadataInternalKeyGuardTest#testReconstructNonReservedRoutesThroughStringPath
#[test]
fn test_reconstruct_non_reserved_routes_through_string_path() {
    let mut m = Metadata::new();
    m.reconstruct("my:customKey", "v1", false);
    assert_eq!(Some("v1"), m.get("my:customKey"));
    m.reconstruct("my:customKey", "v2", true);
    assert_eq!(m.get_values("my:customKey"), ["v1", "v2"]);
}

// Java: MetadataInternalKeyGuardTest#testReconstructIsNotSubjectToReservedKeyGuard
#[test]
fn test_reconstruct_is_not_subject_to_reserved_key_guard() {
    let mut m = Metadata::new();
    panic_msg(|| m.set_str(tcp::TIKA_CONTENT.name(), "thrown-by-guard"));
    assert_eq!(None, m.get(&tcp::TIKA_CONTENT));
    m.reconstruct(tcp::TIKA_CONTENT.name(), "lands-via-reconstruct", false);
    assert_eq!(Some("lands-via-reconstruct"), m.get(&tcp::TIKA_CONTENT));
    let unregistered = format!("{}noSuchRegisteredProperty2", tcp::TIKA_META_PREFIX);
    panic_msg(|| m.set_str(&unregistered, "thrown-by-guard"));
    assert_eq!(None, m.get(&unregistered));
    m.reconstruct(&unregistered, "lands-via-reconstruct", false);
    assert_eq!(Some("lands-via-reconstruct"), m.get(&unregistered));
}

// ---- MetadataKeyPrefixRouteTest ----

fn unique_kp(label: &str) -> KeyPrefix {
    KeyPrefix::file(&format!("prefix-route-test-{label}-{}:", unique()), "d")
}

// Java: MetadataKeyPrefixRouteTest#testAppendAccumulates
#[test]
fn test_append_accumulates() {
    let kp = unique_kp("append");
    let mut m = Metadata::new();
    m.add_prefixed(&kp, "name", "v1");
    m.add_prefixed(&kp, "name", "v2");
    assert_eq!(m.get_values(&kp.key("name")), ["v1", "v2"]);
}

// Java: MetadataKeyPrefixRouteTest#testDistinctNamesLandUnderComposedKeys
#[test]
fn test_distinct_names_land_under_composed_keys() {
    let kp = unique_kp("distinct");
    let mut m = Metadata::new();
    m.add_prefixed(&kp, "a", "1");
    m.add_prefixed(&kp, "b", "2");
    assert_eq!(Some("1"), m.get(&format!("{}a", kp.prefix())));
    assert_eq!(Some("2"), m.get(&format!("{}b", kp.prefix())));
}

// Java: MetadataKeyPrefixRouteTest#testNullPrefixThrows — no null in Rust.

// Java: MetadataKeyPrefixRouteTest#testHostileNamesAreSkippedNotFatal (null name: n/a)
#[test]
fn test_hostile_names_are_skipped_not_fatal() {
    let kp = unique_kp("hostile");
    let mut m = Metadata::new();
    m.add_prefixed(&kp, "", "v");
    m.add_prefixed(&kp, " \t", "v");
    m.add_prefixed(
        &kp,
        &"x".repeat(Metadata::MAX_PREFIX_ROUTE_NAME_LENGTH + 1),
        "v",
    );
    assert_eq!(0, m.len());
}

// Java: MetadataKeyPrefixRouteTest#testMaxLengthNameAccepted
#[test]
fn test_max_length_name_accepted() {
    let kp = unique_kp("max-len");
    let mut m = Metadata::new();
    let name = "x".repeat(Metadata::MAX_PREFIX_ROUTE_NAME_LENGTH);
    m.add_prefixed(&kp, &name, "v");
    assert_eq!(Some("v"), m.get(&kp.key(&name)));
}

// Java: MetadataKeyPrefixRouteTest#testNullValueSkipped
#[test]
fn test_null_value_skipped() {
    let kp = unique_kp("null-value");
    let mut m = Metadata::new();
    m.add_prefixed(&kp, "name", None);
    assert_eq!(0, m.len());
}

// Java: MetadataKeyPrefixRouteTest#testNameFloodCapsNewNamesButNotExistingOnes
#[test]
fn test_name_flood_caps_new_names_but_not_existing_ones() {
    let kp = unique_kp("flood");
    let mut m = Metadata::new();
    m.add_prefixed(&kp, "first", "v");
    for i in 1..Metadata::MAX_PREFIX_ROUTE_NAMES {
        m.add_prefixed(&kp, &format!("n{i}"), "v");
    }
    assert_eq!(Metadata::MAX_PREFIX_ROUTE_NAMES, m.len());
    m.add_prefixed(&kp, "one-too-many", "v");
    assert_eq!(None, m.get(&kp.key("one-too-many")));
    assert_eq!(Metadata::MAX_PREFIX_ROUTE_NAMES, m.len());
    m.add_prefixed(&kp, "first", "v2");
    assert_eq!(m.get_values(&kp.key("first")), ["v", "v2"]);
}

// Java: MetadataKeyPrefixRouteTest#testInstantStoredInCanonicalForm
#[test]
fn test_instant_stored_in_canonical_form() {
    let kp = unique_kp("instant");
    let mut m = Metadata::new();
    let instant = Instant::parse("2026-08-13T01:02:03Z").unwrap();
    m.add_prefixed_instant(&kp, "when", instant);
    assert_eq!(
        Some(date_utils::format_date(instant).as_str()),
        m.get(&kp.key("when"))
    );
}

// Java: MetadataKeyPrefixRouteTest#testUnrepresentableInstantSkippedNotFatal
#[test]
fn test_unrepresentable_instant_skipped_not_fatal() {
    let kp = unique_kp("instant-extreme");
    let mut m = Metadata::new();
    m.add_prefixed_instant(&kp, "when", Instant::MAX);
    m.add_prefixed_instant(&kp, "when", None);
    assert_eq!(0, m.len());
}

// ---- MetadataPutAllTest ----

// Java: MetadataPutAllTest#testMultiValuedKeyCopiesAllValuesInOrder
#[test]
fn test_multi_valued_key_copies_all_values_in_order() {
    let mut src = Metadata::new();
    for v in ["a", "b", "c"] {
        src.add_str("multi", v);
    }
    let mut dest = Metadata::new();
    dest.put_all(&src);
    assert_eq!(dest.get_values("multi"), ["a", "b", "c"]);
}

// Java: MetadataPutAllTest#testReservedKeyCopiesThroughTrustedRoute
#[test]
fn test_reserved_key_copies_through_trusted_route() {
    let mut src = Metadata::new();
    src.reconstruct(tcp::TIKA_CONTENT.name(), "the content", false);
    let mut dest = Metadata::new();
    dest.put_all(&src);
    assert_eq!(Some("the content"), dest.get(&tcp::TIKA_CONTENT));
}

// Java: MetadataPutAllTest#testReservedMultiValuedKeyReplacesWholesale
#[test]
fn test_reserved_multi_valued_key_replaces_wholesale() {
    let name = tcp::TIKA_PARSED_BY.name();
    let property = Property::get(name).expect("tk:parsed-by registered");
    assert!(property.is_multi_value_permitted());
    let mut src = Metadata::new();
    src.add_trusted(name, "v1");
    src.add_trusted(name, "v2");
    let mut dest = Metadata::new();
    dest.add_trusted(name, "pre-existing");
    dest.put_all(&src);
    assert_eq!(dest.get_values(name), ["v1", "v2"]);
}

// Java: MetadataPutAllTest#testLimiterCapsValuesWithoutThrowing
#[test]
fn test_limiter_caps_values_without_throwing() {
    let mut src = Metadata::new();
    for v in ["a", "b", "c", "d"] {
        src.add_str("multi", v);
    }
    let mut factory = StandardMetadataLimiterFactory::new();
    factory.set_max_values_per_field(2);
    let mut dest = Metadata::with_limiter(factory.new_instance());
    dest.put_all(&src);
    // the limiter silently caps at maxValuesPerField and flags truncation
    assert_eq!(dest.get_values("multi"), ["a", "b"]);
    assert_eq!(Some("true"), dest.get(&tcp::TRUNCATED_METADATA));
}

// Java: MetadataPutAllTest#testPerKeyReplaceSemantics
#[test]
fn test_per_key_replace_semantics() {
    let mut src = Metadata::new();
    src.add_str("k", "only");
    let mut dest = Metadata::new();
    for v in ["v1", "v2", "v3"] {
        dest.add_str("k", v);
    }
    dest.put_all(&src);
    assert_eq!(dest.get_values("k"), ["only"]);
}

// Java: MetadataPutAllTest#testKeysAbsentFromOtherAreUntouched
#[test]
fn test_keys_absent_from_other_are_untouched() {
    let mut src = Metadata::new();
    src.add_str("inOther", "x");
    let mut dest = Metadata::new();
    dest.add_str("onlyInDest", "keepme");
    dest.put_all(&src);
    assert_eq!(Some("keepme"), dest.get("onlyInDest"));
    assert_eq!(Some("x"), dest.get("inOther"));
}

// Java: MetadataPutAllTest#testSelfPutAllIsNoOp — the borrow checker forbids
// `m.put_all(&m)`; there is nothing to port.
// Java: MetadataPutAllTest#testNullOtherThrowsNPE — no null in Rust.

// ---- MetadataTypedAccessorsTest ----

// Java: MetadataTypedAccessorsTest#testSetLongAcceptsIntegerProperty
#[test]
fn test_set_long_accepts_integer_property() {
    let mut m = Metadata::new();
    m.set_long(&tiff::IMAGE_WIDTH, 42);
    assert_eq!(Some("42"), m.get(&tiff::IMAGE_WIDTH));
    assert_eq!(Some(42), m.get_long(&tiff::IMAGE_WIDTH));
}

// Java: MetadataTypedAccessorsTest#testSetLongAcceptsRealProperty
#[test]
fn test_set_long_accepts_real_property() {
    let mut m = Metadata::new();
    m.set_long(&xmpdm::TEMPO, 120);
    assert_eq!(Some(120), m.get_long(&xmpdm::TEMPO));
}

// Java: MetadataTypedAccessorsTest#testSetLongRejectsNonNumericProperty
#[test]
fn test_set_long_rejects_non_numeric_property() {
    let mut m = Metadata::new();
    panic_msg(|| m.set_long(&xmpdm::ALBUM, 1));
}

// Java: MetadataTypedAccessorsTest#testGetLongReturnsNullOnTypeMismatch
#[test]
fn test_get_long_returns_null_on_type_mismatch() {
    let mut m = Metadata::new();
    m.set(&xmpdm::ALBUM, "not a number");
    assert_eq!(None, m.get_long(&xmpdm::ALBUM));
}

// Java: MetadataTypedAccessorsTest#testGetLongReturnsNullWhenUnset
#[test]
fn test_get_long_returns_null_when_unset() {
    assert_eq!(None, Metadata::new().get_long(&tiff::IMAGE_WIDTH));
}

// Java: MetadataTypedAccessorsTest#testGetLongReturnsNullOnUnparseableValue
#[test]
fn test_get_long_returns_null_on_unparseable_value() {
    let mut m = Metadata::new();
    m.set_trusted(tiff::IMAGE_WIDTH.name(), "not-a-long");
    assert_eq!(None, m.get_long(&tiff::IMAGE_WIDTH));
}

// Java: MetadataTypedAccessorsTest#testGetBooleanRoundTrips
#[test]
fn test_get_boolean_round_trips() {
    let mut m = Metadata::new();
    m.set_bool(&tiff::FLASH_FIRED, true);
    assert_eq!(Some(true), m.get_bool(&tiff::FLASH_FIRED));
}

// Java: MetadataTypedAccessorsTest#testGetBooleanReturnsNullOnTypeMismatch
#[test]
fn test_get_boolean_returns_null_on_type_mismatch() {
    let mut m = Metadata::new();
    m.set(&xmpdm::ALBUM, "yes");
    assert_eq!(None, m.get_bool(&xmpdm::ALBUM));
}

// Java: MetadataTypedAccessorsTest#testGetBooleanReturnsNullWhenUnset
#[test]
fn test_get_boolean_returns_null_when_unset() {
    assert_eq!(None, Metadata::new().get_bool(&tiff::FLASH_FIRED));
}

// Java: MetadataTypedAccessorsTest#testGetDoubleRoundTripsRealProperty
#[test]
fn test_get_double_round_trips_real_property() {
    let mut m = Metadata::new();
    m.set_double(&xmpdm::DURATION, 3.5);
    assert_eq!(Some(3.5), m.get_double(&xmpdm::DURATION));
}

// Java: MetadataTypedAccessorsTest#testGetDoubleRoundTripsRationalProperty
#[test]
fn test_get_double_round_trips_rational_property() {
    let mut m = Metadata::new();
    m.set_trusted(tiff::EXPOSURE_TIME.name(), "1.5");
    assert_eq!(Some(1.5), m.get_double(&tiff::EXPOSURE_TIME));
}

// Java: MetadataTypedAccessorsTest#testGetDoubleReturnsNullOnTypeMismatch
#[test]
fn test_get_double_returns_null_on_type_mismatch() {
    let mut m = Metadata::new();
    m.set(&xmpdm::ALBUM, "not a double");
    assert_eq!(None, m.get_double(&xmpdm::ALBUM));
}

// Java: MetadataTypedAccessorsTest#testGetDoubleReturnsNullWhenUnset
#[test]
fn test_get_double_returns_null_when_unset() {
    assert_eq!(None, Metadata::new().get_double(&xmpdm::DURATION));
}

// ---- not in Java tests: formatting and sequences ----

#[test]
fn set_double_uses_java_double_to_string() {
    let mut m = Metadata::new();
    for (v, s) in [
        (3.5, "3.5"),
        (1.0, "1.0"),
        (1.0e7, "1.0E7"),
        (0.001, "0.001"),
        (1.0e-4, "1.0E-4"),
        (-123456.789, "-123456.789"),
    ] {
        m.set_double(&xmpdm::DURATION, v);
        assert_eq!(Some(s), m.get(&xmpdm::DURATION), "{v}");
    }
}

#[test]
fn int_sequences() {
    let mut m = Metadata::new();
    m.add_int(&tiff::BITS_PER_SAMPLE, 8);
    m.add_int(&tiff::BITS_PER_SAMPLE, 16);
    assert_eq!(m.get_int_values(&tiff::BITS_PER_SAMPLE).unwrap(), [8, 16]);
    assert_eq!(m.get_long_values(&tiff::BITS_PER_SAMPLE).unwrap(), [8, 16]);
    panic_msg(|| m.clone().add_int(&tiff::IMAGE_WIDTH, 1));
    m.set_values(&tiff::BITS_PER_SAMPLE, &["x"]);
    assert!(m.get_int_values(&tiff::BITS_PER_SAMPLE).is_err());
}
