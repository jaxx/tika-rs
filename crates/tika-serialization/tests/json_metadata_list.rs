// SPDX-License-Identifier: Apache-2.0

//! Port of `JsonMetadataListTest`.

use tika_core::metadata::Metadata;
use tika_core::metadata::tika_core_properties::TIKA_CONTENT;
use tika_serialization::JsonMetadataList;

fn multi(m: &mut Metadata, key: &str, values: &[&str]) {
    for v in values {
        m.add_str(key, *v);
    }
}

// Java: JsonMetadataListTest#testListBasic
#[test]
fn test_list_basic() {
    let mut m1 = Metadata::new();
    multi(&mut m1, "k1", &["v1", "v2", "v3", "v4", "v4"]);
    m1.add_str("k2", "v1");
    let mut m2 = Metadata::new();
    multi(&mut m2, "k3", &["v1", "v2", "v3", "v4", "v4"]);
    m2.add_str("k4", "v1");
    let list = vec![m1, m2];
    let json = JsonMetadataList::new();
    let written = json.to_json_string(Some(&list), false);
    assert_eq!(Some(list), json.from_json_str(&written).unwrap());
}

// Java: JsonMetadataListTest#testListNull
#[test]
fn test_list_null() {
    let json = JsonMetadataList::new();
    let mut writer = Vec::new();
    json.to_json(None, &mut writer).unwrap();
    assert_eq!("null", String::from_utf8(writer).unwrap().trim());
    // Java: fromJson(null reader) is null; here, a JSON null
    assert_eq!(None, json.from_json_str("null").unwrap());
}

// Java: JsonMetadataListTest#testListCorrupted
#[test]
fn test_list_corrupted() {
    let json = "[{\"k1\":[\"v1\",\"v2\",\"v3\",\"v4\",\"v4\"],\"k2\":\"v1\"},\
                \"k3\":[\"v1\",\"v2\",\"v3\",\"v4\",\"v4\"],\"k4\":\"v1\"}]";
    assert!(JsonMetadataList::new().from_json_str(json).is_err());
}

// Java: JsonMetadataListTest#testPrettyPrint
#[test]
fn test_pretty_print() {
    let mut m1 = Metadata::new();
    m1.add(&TIKA_CONTENT, "this is the content");
    multi(&mut m1, "zk1", &["v1", "v2", "v3", "v4", "v4"]);
    m1.add_str("zk2", "v1");
    let mut m2 = Metadata::new();
    multi(&mut m2, "k3", &["v1", "v2", "v3", "v4", "v4"]);
    m2.add_str("k4", "v1");
    let list = vec![m1, m2];
    let mut json = JsonMetadataList::new();
    let mut writer = Vec::new();
    json.to_json(Some(&list), &mut writer).unwrap();
    assert!(writer.starts_with(b"["));

    json.pretty_print = true;
    let mut writer = Vec::new();
    json.to_json(Some(&list), &mut writer).unwrap();
    let expected = "[ {\n  \"zk1\" : [ \"v1\", \"v2\", \"v3\", \"v4\", \"v4\" ],\n  \"zk2\" : \
                    \"v1\",\n  \"tk:content\" : \"this is the content\"\n}, {\n  \"k3\" : [ \
                    \"v1\", \"v2\", \"v3\", \"v4\", \"v4\" ],\n  \"k4\" : \"v1\"\n} ]";
    assert_eq!(expected, String::from_utf8(writer).unwrap());

    json.pretty_print = false;
    let mut writer = Vec::new();
    json.to_json(Some(&list), &mut writer).unwrap();
    assert!(writer.starts_with(b"["));
}

// Java: JsonMetadataListTest#testLargeValues
#[test]
fn test_large_values() {
    let mut m = Metadata::new();
    m.add_str("large_value", "v".repeat(30_000_000).as_str());
    let list = vec![m.clone(), m];
    // within the list's default 200M string limit
    let json = JsonMetadataList::new();
    let written = json.to_json_string(Some(&list), false);
    assert_eq!(Some(list), json.from_json_str(&written).unwrap());
}
