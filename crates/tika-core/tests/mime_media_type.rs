// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/mime/MediaTypeTest.java`.

use std::collections::{BTreeMap, HashMap};

use tika_core::mime::MediaType;

fn mt(t: &str, s: &str, p: &HashMap<&str, &str>) -> String {
    MediaType::with_params(t, s, p.iter().map(|(k, v)| (*k, *v))).to_string()
}

// Java: MediaTypeTest#testBasics
#[test]
fn test_basics() {
    assert_eq!(
        "application/octet-stream",
        MediaType::new("application", "octet-stream").to_string()
    );
    assert_eq!("text/plain", MediaType::new("text", "plain").to_string());

    let mut parameters = HashMap::new();
    assert_eq!("text/plain", mt("text", "plain", &parameters));

    parameters.insert("charset", "UTF-8");
    assert_eq!(
        "text/plain; charset=UTF-8",
        mt("text", "plain", &parameters)
    );

    parameters.insert("x-eol-style", "crlf");
    assert_eq!(
        "text/plain; charset=UTF-8; x-eol-style=crlf",
        mt("text", "plain", &parameters)
    );
}

// Java: MediaTypeTest#testLowerCase
#[test]
fn test_lower_case() {
    assert_eq!("text/plain", MediaType::new("TEXT", "PLAIN").to_string());
    assert_eq!("text/plain", MediaType::new("Text", "Plain").to_string());

    let mut parameters = HashMap::new();
    assert_eq!("text/plain", mt("text", "PLAIN", &parameters));

    parameters.insert("CHARSET", "UTF-8");
    assert_eq!(
        "text/plain; charset=UTF-8",
        mt("TEXT", "plain", &parameters)
    );

    parameters.insert("X-Eol-Style", "crlf");
    assert_eq!(
        "text/plain; charset=UTF-8; x-eol-style=crlf",
        mt("TeXt", "PlAiN", &parameters)
    );
}

// Java: MediaTypeTest#testTrim
#[test]
fn test_trim() {
    assert_eq!(
        "text/plain",
        MediaType::new(" text ", " plain ").to_string()
    );
    assert_eq!(
        "text/plain",
        MediaType::new("\ttext", "plain\t").to_string()
    );

    let mut parameters = HashMap::new();
    assert_eq!("text/plain", mt("text\r\n", " \tplain", &parameters));

    parameters.insert(" charset", "UTF-8");
    assert_eq!(
        "text/plain; charset=UTF-8",
        mt("\n\ntext", "plain \r", &parameters)
    );

    parameters.insert("\r\n\tx-eol-style  \t", "crlf");
    assert_eq!(
        "text/plain; charset=UTF-8; x-eol-style=crlf",
        mt("    text", "\tplain ", &parameters)
    );
}

// Java: MediaTypeTest#testQuote
#[test]
fn test_quote() {
    let mut parameters = HashMap::new();
    parameters.insert("a", " value with spaces ");
    parameters.insert("b", "text/plain");
    parameters.insert("c", r#"()<>@,;:\"/[]?="#);
    assert_eq!(
        r#"text/plain; a=" value with spaces "; b="text\/plain"; c="\(\)\<\>\@\,\;\:\\\"\/\[\]\?\=""#,
        mt("text", "plain", &parameters)
    );
}

// Java: MediaTypeTest#testParseWithParams
#[test]
fn test_parse_with_params() {
    let t = MediaType::parse("text/html;charset=UTF-8;foo=bar;foo2=bar2").unwrap();
    let keys: Vec<&str> = t.parameters().keys().map(String::as_str).collect();
    assert_eq!(keys, ["charset", "foo", "foo2"]);
}

// Java: MediaTypeTest#testParseWithParamsAndQuotedCharset
#[test]
fn test_parse_with_params_and_quoted_charset() {
    let t = MediaType::parse("text/html;charset=\"UTF-8\"").unwrap();
    let expected = BTreeMap::from([("charset".to_string(), "UTF-8".to_string())]);
    assert_eq!(&expected, t.parameters());

    let t = MediaType::parse("text/html;charset='UTF-8';test=\"true\";unquoted=here").unwrap();
    assert_eq!(3, t.parameters().len());
    assert_eq!("UTF-8", t.parameters()["charset"]);
    assert_eq!("true", t.parameters()["test"]);
    assert_eq!("here", t.parameters()["unquoted"]);
}

// Java: MediaTypeTest#testParseNoParams
#[test]
fn test_parse_no_params() {
    let t = MediaType::parse("text/html").unwrap();
    assert!(t.parameters().is_empty());
}

// Java: MediaTypeTest#testParseNoParamsWithSemi
#[test]
fn test_parse_no_params_with_semi() {
    let t = MediaType::parse("text/html;").unwrap();
    assert!(t.parameters().is_empty());
}

// Java: MediaTypeTest#testOddParameters
#[test]
fn test_odd_parameters() {
    for s in [
        "text/html;; charset=UTF-8",
        "text/html;; charset=\"UTF-8\"",
        "text/html;; charset=\"UTF-8",
    ] {
        assert_eq!(
            "text/html; charset=UTF-8",
            MediaType::parse(s).unwrap().to_string()
        );
    }
}

// Not in MediaTypeTest: covers the CHARSET_FIRST_PATTERN branch of parse().
#[test]
fn parse_charset_first_and_rejects() {
    assert_eq!(
        "text/html; charset=utf-8",
        MediaType::parse("charset=utf-8; text/html")
            .unwrap()
            .to_string()
    );
    assert_eq!(None, MediaType::parse("texthtml"));
    assert_eq!(None, MediaType::parse("text/"));
    assert_eq!(None, MediaType::parse("te xt/html"));
}

// Not in MediaTypeTest: accessors and base type.
#[test]
fn accessors_and_base_type() {
    let t = MediaType::parse(" Text / HTML ; Charset=UTF-8").unwrap();
    assert_eq!("text", t.type_());
    assert_eq!("html", t.subtype());
    assert!(t.has_parameters());
    assert_eq!("text/html", t.base_type().to_string());
    let with = t.with_param("foo", "bar");
    assert_eq!("text/html; charset=UTF-8; foo=bar", with.to_string());
}
