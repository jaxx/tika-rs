// SPDX-License-Identifier: Apache-2.0

//! Port of `JsonMetadataTest`.

use tika_core::metadata::Metadata;
use tika_core::metadata::tika_core_properties::{TIKA_CONTENT, TIKA_PARSED_BY};
use tika_serialization::{JsonMetadata, StreamReadConstraints};

fn newlines(s: &str) -> String {
    let mut out = String::new();
    let mut in_break = false;
    for c in s.chars() {
        if c == '\r' || c == '\n' {
            if !in_break {
                out.push_str("[NEWLINE]");
            }
            in_break = true;
        } else {
            out.push(c);
            in_break = false;
        }
    }
    out
}

// Java: JsonMetadataTest#testBasicSerializationAndDeserialization
#[test]
fn test_basic_serialization_and_deserialization() {
    let mut metadata = Metadata::new();
    metadata.add(&TIKA_CONTENT, "this is the content");
    metadata.add_str("k1", "v1");
    metadata.add_str("k1", "v2");
    metadata.add_str("k3", "v3");
    metadata.add_str("k3", "v3");
    metadata.add_str("k4", "500,000");
    metadata.add_str(
        "alma_mater",
        "\u{666E}\u{6797}\u{65AF}\u{987F}\u{5927}\u{5B66}",
    );
    metadata.add_str("url", "/myApp/myAction.html?method=router&cmd=1");
    metadata.add_str("html", "<html><body>&amp;&nbsp;</body></html>");
    metadata.add_str("json_escapes", "the: \"quick\" brown, fox");

    let mut json = JsonMetadata::new();
    let written = json.to_json_string(Some(&metadata));
    let deserialized = json.from_json_str(&written).unwrap().unwrap();
    assert_eq!(8, deserialized.names().count());
    assert_eq!(metadata, deserialized);
    assert_eq!(
        6,
        deserialized
            .get("alma_mater")
            .unwrap()
            .encode_utf16()
            .count()
    );

    json.pretty_print = true;
    let expected = "{[NEWLINE]  \"alma_mater\" : \"普林斯顿大学\",[NEWLINE]  \"html\" : \
                    \"<html><body>&amp;&nbsp;</body></html>\",[NEWLINE]  \"json_escapes\" : \
                    \"the: \\\"quick\\\" brown, fox\",[NEWLINE]  \"k1\" : [ \"v1\", \"v2\" \
                    ],[NEWLINE]  \"k3\" : [ \"v3\", \"v3\" ],[NEWLINE]  \"k4\" : \
                    \"500,000\",[NEWLINE]  \"url\" : \
                    \"/myApp/myAction.html?method=router&cmd=1\",[NEWLINE]  \"tk:content\" : \
                    \"this is the content\"[NEWLINE]}";
    assert_eq!(expected, newlines(&json.to_json_string(Some(&metadata))));
}

// Java: JsonMetadataTest#testDeserializationException
#[test]
fn test_deserialization_exception() {
    let json = "{\"k1\":[\"v1\",\"v2\"],\"k3\":\"v3\",\"k4\":500,000}";
    assert!(JsonMetadata::new().from_json_str(json).is_err());
}

// Java: JsonMetadataTest#testNull
#[test]
fn test_null() {
    let mut writer = Vec::new();
    JsonMetadata::new().to_json(None, &mut writer).unwrap();
    assert_eq!(b"null".to_vec(), writer);
}

// Java: JsonMetadataTest#testLargeNumberOfKeys
#[test]
fn test_large_number_of_keys() {
    let mut m = Metadata::new();
    for i in 0..100_000 {
        m.set_str(&i.to_string(), format!("val_{i}").as_str());
    }
    let json = JsonMetadata::new();
    let deserialized = json
        .from_json_str(&json.to_json_string(Some(&m)))
        .unwrap()
        .unwrap();
    assert_eq!(m, deserialized);
}

// Java: JsonMetadataTest#testLargeValues
#[test]
fn test_large_values() {
    let mut m = Metadata::new();
    m.add_str("large_value", "v".repeat(30_000_000).as_str());
    let mut json = JsonMetadata::new();
    let written = json.to_json_string(Some(&m));
    // the default 20M string limit refuses it (Java's test raises the
    // limit by loading tika-config-json.json)
    assert!(json.from_json_str(&written).is_err());
    json.constraints = StreamReadConstraints {
        max_string_length: 50_000_000,
        ..json.constraints
    };
    assert_eq!(m, json.from_json_str(&written).unwrap().unwrap());
}

// Java: JsonMetadataTest#testInternalKeysRoundTrip
#[test]
fn test_internal_keys_round_trip() {
    let mut m = Metadata::new();
    m.set(&TIKA_CONTENT, "the content");
    m.add(&TIKA_PARSED_BY, "org.apache.tika.parser.DefaultParser");
    m.add(&TIKA_PARSED_BY, "org.apache.tika.parser.pdf.PDFParser");
    m.add_str("k1", "v1");
    let json = JsonMetadata::new();
    let deserialized = json
        .from_json_str(&json.to_json_string(Some(&m)))
        .unwrap()
        .unwrap();
    assert_eq!(Some("the content"), deserialized.get(&TIKA_CONTENT));
    assert_eq!(
        [
            "org.apache.tika.parser.DefaultParser",
            "org.apache.tika.parser.pdf.PDFParser"
        ],
        deserialized.get_values(&TIKA_PARSED_BY)
    );
    assert_eq!(m, deserialized);
}
