// SPDX-License-Identifier: Apache-2.0

//! Port of `TextAndCSVParserTest`.

mod common;

use std::sync::Arc;

use common::*;
use regex::Regex;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties as tcp};
use tika_core::mime::MediaType;
use tika_core::parser::Parser;
use tika_parser_text::TextAndCSVParser;
use tika_parser_text::csv::{DELIMITER_PROPERTY, NUM_COLUMNS, NUM_ROWS, TextAndCSVConfig};

const CSV: &str =
    "the,quick,brown\tfox\njumped \tover,the\tlazy,\tdog\nand then,ran,down\tthe\tstreet";
const TSV: &str =
    "the\tquick\tbrown,fox\njumped ,over\tthe,lazy\t,dog\nand then\tran\tdown,the,street";

fn expected_tsv() -> String {
    Regex::new("[\r\n\t ]+")
        .unwrap()
        .replace_all(
            "<table><tr> <td>the</td> <td>quick</td> <td>brown,fox</td></tr>\n\
             <tr> <td>jumped ,over</td> <td>the,lazy</td> <td>,dog</td></tr>\n\
             <tr> <td>and then</td> <td>ran</td> <td>down,the,street</td></tr>\n\
             </table>",
            " ",
        )
        .into_owned()
}

fn expected_csv() -> String {
    Regex::new(",+")
        .unwrap()
        .replace_all(&expected_tsv(), " ")
        .into_owned()
}

/// `tika-config-csv.json`: the text-and-csv parser with `minConfidence`
/// 0.2.
fn parser() -> Arc<dyn Parser> {
    let mut config = TextAndCSVConfig::new();
    config.set_min_confidence(0.2);
    auto_detect_parser(vec![Arc::new(TextAndCSVParser::with_config(config))])
}

fn named(name: &str) -> Metadata {
    let mut metadata = Metadata::new();
    metadata.set(&tcp::RESOURCE_NAME_KEY, name);
    metadata
}

fn assert_media_type_equals(csv: &str, charset: &str, delimiter: &str, observed: Option<&str>) {
    let expected = MediaType::with_params(
        "text",
        csv,
        [("charset", charset), ("delimiter", delimiter)],
    );
    let observed = MediaType::parse(observed.expect("media type string must not be null"));
    assert_eq!(Some(expected), observed);
}

fn assert_contains_ignore_white_space_diffs(expected: &str, xml: &str) {
    assert_contains(
        expected,
        &Regex::new("[\r\n\t ]").unwrap().replace_all(xml, " "),
    );
}

fn delimiter(r: &XmlResult) -> Option<&str> {
    r.metadata.get(&*DELIMITER_PROPERTY)
}

fn content_type(r: &XmlResult) -> Option<&str> {
    r.metadata.get(&*http_headers::CONTENT_TYPE)
}

// Java: TextAndCSVParserTest#testCSV_UTF8
#[test]
fn test_csv_utf8() {
    let r = get_xml_bytes(CSV.as_bytes(), parser().as_ref(), named("test.csv"));
    assert_eq!(Some("comma"), delimiter(&r));
    assert_media_type_equals("csv", "windows-1252", "comma", content_type(&r));
    assert_contains_ignore_white_space_diffs(&expected_csv(), &r.xml);
    assert_eq!(Some(3), r.metadata.get_int(&NUM_COLUMNS));
    assert_eq!(Some(3), r.metadata.get_int(&NUM_ROWS));
}

// Java: TextAndCSVParserTest#testCSV_UTF8_TypeOverride
#[test]
fn test_csv_utf8_type_override() {
    let mut metadata = Metadata::new();
    metadata.set(&tcp::CONTENT_TYPE_USER_OVERRIDE, "text/csv; charset=UTF-8");
    let r = get_xml_bytes(CSV.as_bytes(), parser().as_ref(), metadata);
    assert_eq!(Some("comma"), delimiter(&r));
    assert_media_type_equals("csv", "UTF-8", "comma", content_type(&r));
    assert_contains_ignore_white_space_diffs(&expected_csv(), &r.xml);
}

// Java: TextAndCSVParserTest#testCSV_UTF8_Type
#[test]
fn test_csv_utf8_type() {
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "text/csv");
    let r = get_xml_bytes(CSV.as_bytes(), parser().as_ref(), metadata);
    assert_eq!(Some("comma"), delimiter(&r));
    assert_media_type_equals("csv", "windows-1252", "comma", content_type(&r));
    assert_contains_ignore_white_space_diffs(&expected_csv(), &r.xml);
}

// Java: TextAndCSVParserTest#testCSV_UTF16LE
#[test]
fn test_csv_utf16le() {
    let r = get_xml_bytes(&utf16le(CSV), parser().as_ref(), named("test.csv"));
    assert_eq!(Some("comma"), delimiter(&r));
    assert_media_type_equals("csv", "UTF-16LE", "comma", content_type(&r));
    assert_contains_ignore_white_space_diffs(&expected_csv(), &r.xml);
}

// Java: TextAndCSVParserTest#testCSV_UTF16LE_BOM
#[test]
fn test_csv_utf16le_bom() {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(utf16le(CSV));
    let r = get_xml_bytes(&bytes, parser().as_ref(), named("test.csv"));
    assert_eq!(Some("comma"), delimiter(&r));
    assert_media_type_equals("csv", "UTF-16LE", "comma", content_type(&r));
    assert_contains_ignore_white_space_diffs(&expected_csv(), &r.xml);
}

// Java: TextAndCSVParserTest#testTSV_UTF8
#[test]
fn test_tsv_utf8() {
    let r = get_xml_bytes(TSV.as_bytes(), parser().as_ref(), named("test.csv"));
    assert_eq!(Some("tab"), delimiter(&r));
    assert_media_type_equals("tsv", "windows-1252", "tab", content_type(&r));
    assert_contains_ignore_white_space_diffs(&expected_tsv(), &r.xml);
}

// Java: TextAndCSVParserTest#testTSV_UTF16LE
#[test]
fn test_tsv_utf16le() {
    let r = get_xml_bytes(&utf16le(TSV), parser().as_ref(), named("test.csv"));
    assert_eq!(Some("tab"), delimiter(&r));
    assert_media_type_equals("tsv", "UTF-16LE", "tab", content_type(&r));
    assert_contains_ignore_white_space_diffs(&expected_tsv(), &r.xml);
}

// Java: TextAndCSVParserTest#testBadCsv
#[test]
fn test_bad_csv() {
    // a quote mid-cell fails the comma hypothesis, so this is text
    let csv = "the,quick\nbrown,\"la\"zy\"\nbrown,\"dog\n";
    let r = get_xml_bytes(csv.as_bytes(), parser().as_ref(), named("test.csv"));
    assert_eq!(None, delimiter(&r));
    assert_eq!(Some("text/plain; charset=windows-1252"), content_type(&r));
    assert_contains("the,quick", &r.xml);
}

// Java: TextAndCSVParserTest#testNonCSV
#[test]
fn test_non_csv() {
    // TIKA-2836
    let bytes = b"testcsv\ntestcsv testcsv;;; testcsv";
    for name in ["test.csv", "test.txt"] {
        let r = get_xml_bytes(bytes, parser().as_ref(), named(name));
        assert_contains("text/plain", content_type(&r).unwrap());
    }
}

// Java: TextAndCSVParserTest#testLong
#[test]
fn test_long() {
    // the sniffers' mark/reset
    let line = "2,".repeat(10) + "\n";
    let text = line.repeat(1000);
    let r = get_xml_bytes(text.as_bytes(), parser().as_ref(), Metadata::new());
    assert_media_type_equals("csv", "windows-1252", "comma", content_type(&r));
}

// Java: TextAndCSVParserTest#testSubclassingMimeTypesRemain
#[test]
fn test_subclassing_mime_types_remain() {
    let r = get_xml_file("testVCalendar.vcs", default_auto_detect_parser().as_ref());
    assert_eq!(
        Some("text/x-vcalendar; charset=windows-1252"),
        content_type(&r)
    );
}

// Java: TextAndCSVParserTest#testCustomizingDelimiter
#[test]
fn test_customizing_delimiter() {
    // tika-config-colon-delimiter.json
    let mut config = TextAndCSVConfig::new();
    config
        .set_name_to_delimiter_map([("comma", ","), ("colon", ":")])
        .unwrap();
    let p = auto_detect_parser(vec![Arc::new(TextAndCSVParser::with_config(config))]);
    let r = get_xml_file("testColonDelimited.txt", p.as_ref());
    assert_eq!(Some("colon"), delimiter(&r));
    assert_contains("colon", content_type(&r).unwrap());
}
