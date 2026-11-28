// SPDX-License-Identifier: Apache-2.0

//! Not a Java test: what Jackson writes and reads, pinned from the Tika 4
//! jar on JDK 21 (a probe running these cases): key order, escaping,
//! pretty printing, typed values, and the reader's edge cases.

use tika_core::metadata::tika_core_properties as tcp;
use tika_core::metadata::{Metadata, tiff, tika_paged_text};
use tika_serialization::{JsonMetadata, JsonMetadataList, pretty_metadata_key_compare};

const CTL: &str = "a\u{1}b\u{1f}c\u{7f}d\te\nf\rg\u{8}h\u{c}i/j\\k\"l\u{2028}m\u{e9}n";
const CTL_JSON: &str =
    "\"a\\u0001b\\u001Fc\u{7f}d\\te\\nf\\rg\\bh\\fi/j\\\\k\\\"l\u{2028}m\u{e9}n\"";

fn sample() -> Metadata {
    let mut m = Metadata::new();
    m.add_str("ctl", CTL);
    for k in ["zeta", "alpha", "Beta", "b", "dc:title", "a10", "a9", "Z"] {
        m.add_str(k, "v");
    }
    m.set(&tcp::TIKA_CONTENT, "C");
    m.add_str("multi", "1");
    m.add_str("multi", "2");
    m
}

#[test]
fn compact_keeps_java_hash_map_order() {
    let expected = format!(
        "{{\"zeta\":\"v\",\"a10\":\"v\",\"b\":\"v\",\"dc:title\":\"v\",\"alpha\":\"v\",\
         \"a9\":\"v\",\"ctl\":{CTL_JSON},\"Z\":\"v\",\"tk:content\":\"C\",\"Beta\":\"v\",\
         \"multi\":[\"1\",\"2\"]}}"
    );
    let json = JsonMetadata::new();
    assert_eq!(expected, json.to_json_string(Some(&sample())));
    assert_eq!("{}", json.to_json_string(Some(&Metadata::new())));
    assert_eq!(
        format!("[{{}},{expected}]"),
        JsonMetadataList::new().to_json_string(Some(&[Metadata::new(), sample()]), false)
    );
}

#[test]
fn pretty_sorts_with_content_last() {
    let expected = format!(
        "{{\n  \"Beta\" : \"v\",\n  \"Z\" : \"v\",\n  \"a10\" : \"v\",\n  \"a9\" : \"v\",\n  \
         \"alpha\" : \"v\",\n  \"b\" : \"v\",\n  \"ctl\" : {CTL_JSON},\n  \"dc:title\" : \
         \"v\",\n  \"multi\" : [ \"1\", \"2\" ],\n  \"zeta\" : \"v\",\n  \"tk:content\" : \
         \"C\"\n}}"
    );
    let json = JsonMetadata {
        pretty_print: true,
        ..JsonMetadata::new()
    };
    assert_eq!(expected, json.to_json_string(Some(&sample())));
    assert_eq!("{ }", json.to_json_string(Some(&Metadata::new())));
    let list = JsonMetadataList::new();
    assert_eq!("[ ]", list.to_json_string(Some(&[]), true));
    assert_eq!(
        "[ { } ]",
        list.to_json_string(Some(&[Metadata::new()]), true)
    );
}

fn typed() -> Metadata {
    let mut t = Metadata::new();
    t.set_int(&tcp::EMBEDDED_DEPTH, 3);
    t.set(
        &tcp::TIKA_CHUNKS,
        "[{\"a\": 1.50e3, \"b\":[true,null,\"x\"]}, {}, []]",
    );
    t.set(&tiff::IMAGE_WIDTH, "042");
    t.set(&tiff::EXPOSURE_TIME, "1.5E-3");
    t.set(&tiff::F_NUMBER, "-0.0");
    for p in [7, 8, 9] {
        t.add_int(&tika_paged_text::PAGE_NUMBERS, p);
    }
    t.set(&tcp::HAS_SIGNATURE, "true");
    t.set(&tcp::IS_ENCRYPTED, "TRUE");
    t.set_trusted("tk:unknown", "5");
    t
}

#[test]
fn typed_values() {
    let mut json = JsonMetadata {
        typed_values: true,
        ..JsonMetadata::new()
    };
    assert_eq!(
        "{\"tk:chunks\":[{\"a\":1.50e3,\"b\":[true,null,\"x\"]},{},[]],\
         \"tk:page:numbers\":[7,8,9],\"exif:FNumber\":\"-0.0\",\"tk:has-signature\":true,\
         \"tk:encrypted\":\"TRUE\",\"tk:embedded-depth\":3,\"tk:unknown\":\"5\",\
         \"tiff:ImageWidth\":\"042\",\"exif:ExposureTime\":\"1.5E-3\"}",
        json.to_json_string(Some(&typed()))
    );
    json.pretty_print = true;
    assert_eq!(
        "{\n  \"exif:ExposureTime\" : \"1.5E-3\",\n  \"exif:FNumber\" : \"-0.0\",\n  \
         \"tiff:ImageWidth\" : \"042\",\n  \"tk:chunks\" : [ {\n    \"a\" : 1.50e3,\n    \
         \"b\" : [ true, null, \"x\" ]\n  }, { }, [ ] ],\n  \"tk:embedded-depth\" : 3,\n  \
         \"tk:encrypted\" : \"TRUE\",\n  \"tk:has-signature\" : true,\n  \
         \"tk:page:numbers\" : [ 7, 8, 9 ],\n  \"tk:unknown\" : \"5\"\n}",
        json.to_json_string(Some(&typed()))
    );
    json.pretty_print = false;
    let chunks = |value: &str| {
        let mut t2 = Metadata::new();
        t2.set(&tcp::TIKA_CHUNKS, value);
        t2.add_str("x", "1");
        json.to_json_string(Some(&t2))
    };
    assert_eq!(
        "{\"tk:chunks\":\"[1,2]\",\"x\":\"1\"}",
        chunks("[1,2]"),
        "an array of scalars stays a string"
    );
    assert_eq!(
        "{\"tk:chunks\":\"{\\\"a\\\":1} {\\\"b\\\":2}\",\"x\":\"1\"}",
        chunks("{\"a\":1} {\"b\":2}"),
        "two documents"
    );
    assert_eq!(
        "{\"tk:chunks\":{\"a\":\"\u{e9}\\n\"},\"x\":\"1\"}",
        chunks("  {\"a\" :\t\"\\u00e9\\n\"}  ")
    );
    assert_eq!(
        "{\"tk:chunks\":\"{\\\"a\\\":[[[[[[[[[1]]]]]]]]]}\",\"x\":\"1\"}",
        chunks("{\"a\":[[[[[[[[[1]]]]]]]]]}"),
        "depth 10: too deep to read back nested in an object"
    );
    assert_eq!(
        "{\"tk:chunks\":{\"a\":[[[[[[[[1]]]]]]]]},\"x\":\"1\"}",
        chunks("{\"a\":[[[[[[[[1]]]]]]]]}")
    );
    assert_eq!(
        "{\"tk:chunks\":{\"a\":1,\"a\":2},\"x\":\"1\"}",
        chunks("{\"a\":1,\"a\":2}"),
        "duplicate keys are kept"
    );
    // untyped, everything is a string
    assert_eq!(
        "{\"tk:chunks\":\"[{\\\"a\\\": 1.50e3, \\\"b\\\":[true,null,\\\"x\\\"]}, {}, []]\",\
         \"tk:page:numbers\":[\"7\",\"8\",\"9\"],\"exif:FNumber\":\"-0.0\",\
         \"tk:has-signature\":\"true\",\"tk:encrypted\":\"TRUE\",\"tk:embedded-depth\":\"3\",\
         \"tk:unknown\":\"5\",\"tiff:ImageWidth\":\"042\",\"exif:ExposureTime\":\"1.5E-3\"}",
        JsonMetadata::new().to_json_string(Some(&typed()))
    );
}

/// Java's probe output: names sorted, `name=[v1, v2];`.
fn show(m: Option<Metadata>) -> String {
    let Some(m) = m else {
        return "NULL".into();
    };
    let mut names: Vec<&str> = m.names().collect();
    names.sort();
    names
        .iter()
        .map(|n| format!("{n}=[{}];", m.get_values(*n).join(", ")))
        .collect()
}

#[test]
fn reading() {
    let json = JsonMetadata::new();
    let read = |s: &str| json.from_json_str(s).map(show);
    for (input, expected) in [
        (
            "{\"a\":null,\"b\":1.50e3,\"c\":true,\"d\":[],\"e\":[1,null,\"x\"],\
             \"f\":{\"x\" : [1, {\"y\":\"\\u00e9\"}]},\"g\":[[1]],\"h\":{}}",
            "a=[null];b=[1.50e3];c=[true];e=[1, null, x];f=[{\"x\":[1,{\"y\":\"\u{e9}\"}]}];\
             g=[[[1]]];h=[{}];",
        ),
        ("null", "NULL"),
        ("[\"a\"]", ""),
        ("\"s\"", ""),
        ("{\"a\":\"1\"} trailing", "a=[1];"),
        ("{\"a\":[[[[[[[[[1]]]]]]]]]}", "a=[[[[[[[[[[1]]]]]]]]]];"),
        ("{\"a\":\"1\",\"a\":\"2\"}", "a=[2];"),
        (
            "{\"tk:content\":\"c\",\"tk:parsed-by\":[\"p1\",\"p2\"]}",
            "tk:content=[c];tk:parsed-by=[p1, p2];",
        ),
        ("{\"a\":\"\\ud83d\\ude00\\/\"}", "a=[\u{1F600}/];"),
    ] {
        assert_eq!(expected, read(input).unwrap(), "{input}");
    }
    for bad in [
        "{\"a\":\"1\",}",
        "{\"a\":01}",
        "{'a':\"1\"}",
        "{\"a\":\"x\ty\"}",
        "{\"a\":[[[[[[[[[[1]]]]]]]]]]}",
        "",
        "{\"a\":NaN}",
        "{\"a\":-}",
        "{\"a\":1.}",
        "{\"a\" \"1\"}",
        "{\"a\":\"1\"",
        "{\"a\":[1,2}",
    ] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

#[test]
fn reading_lists() {
    let json = JsonMetadataList::new();
    let read = |s: &str| {
        json.from_json_str(s).map(|l| match l {
            None => "NULLLIST".to_string(),
            Some(l) => l
                .into_iter()
                .map(|m| format!("<{}>", show(Some(m))))
                .collect(),
        })
    };
    assert_eq!("", read("[]").unwrap());
    assert_eq!("NULLLIST", read("null").unwrap());
    assert_eq!("<a=[1];>", read("[{\"a\":\"1\"}] x").unwrap());
    assert!(read("{\"a\":\"1\"}").is_err());
    // Java reads a null element as null, and loops on a string element
    assert!(read("[{\"a\":\"1\"},null,{}]").is_err());
    assert!(read("[\"x\"]").is_err());
}

#[test]
fn pretty_key_comparator() {
    use std::cmp::Ordering::*;
    assert_eq!(Greater, pretty_metadata_key_compare(None, Some("a")));
    assert_eq!(Less, pretty_metadata_key_compare(Some("a"), None));
    assert_eq!(
        Greater,
        pretty_metadata_key_compare(Some("tk:content"), Some("z"))
    );
    assert_eq!(
        Equal,
        pretty_metadata_key_compare(Some("tk:content"), Some("tk:content"))
    );
    assert_eq!(Less, pretty_metadata_key_compare(Some("B"), Some("a")));
}
