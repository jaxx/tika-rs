// SPDX-License-Identifier: Apache-2.0

//! Port of `PatternsTest`, plus tests for the lookup order and conflict
//! rules (no Java test covers them directly).

use tika_core::mime::{MediaType, MediaTypeRegistry, MimeType, Patterns};

fn mt(s: &str) -> MediaType {
    MediaType::parse(s).unwrap()
}

fn setup() -> (Patterns, MediaTypeRegistry, MimeType) {
    (
        Patterns::new(),
        MediaTypeRegistry::new(),
        MimeType::new(mt("text/plain")),
    )
}

// Java: PatternsTest#testAdd — n/a: every case passes a null pattern or type.
// Java: PatternsTest#testMatches — n/a: passes a null name.

// Java: PatternsTest#testExtension
#[test]
fn test_extension() {
    let (mut patterns, registry, _) = setup();
    let mut doc = MimeType::new(mt("application/vnd.ms-word"));
    patterns.add("*.doc", &mut doc, &registry).unwrap();
    assert_eq!(".doc", doc.get_extension());
}

// Java: PatternsTest#testSerializationRoundTrip — serialization is n/a; the
// glob match it asserts is kept.
#[test]
fn test_serialization_round_trip() {
    let (mut patterns, registry, mut text) = setup();
    patterns.add("*ile*.txt", &mut text, &registry).unwrap();
    assert_eq!(Some(text.get_type()), patterns.matches("file7.txt"));
}

#[test]
fn exact_name_beats_extension_and_glob() {
    let (mut p, r, mut text) = setup();
    let mut make = MimeType::new(mt("text/x-makefile"));
    let mut c = MimeType::new(mt("text/x-c"));
    p.add("Makefile", &mut make, &r).unwrap();
    p.add("*file", &mut text, &r).unwrap();
    p.add("Make*", &mut c, &r).unwrap();
    assert_eq!(Some(make.get_type()), p.matches("Makefile"));
    assert_eq!(Some(text.get_type()), p.matches("Rakefile"));
    assert_eq!(Some(c.get_type()), p.matches("Makefile.am"));
    // Case-sensitive: Java does not retry in lower case here.
    assert_eq!(None, p.matches("makefile.am"));
}

#[test]
fn longest_extension_wins() {
    let (mut p, r, _) = setup();
    let mut gz = MimeType::new(mt("application/gzip"));
    let mut tgz = MimeType::new(mt("application/x-gtar"));
    p.add("*.gz", &mut gz, &r).unwrap();
    p.add("*.tar.gz", &mut tgz, &r).unwrap();
    assert_eq!(Some(tgz.get_type()), p.matches("data.tar.gz"));
    assert_eq!(Some(gz.get_type()), p.matches("data.gz"));
    assert_eq!(Some(gz.get_type()), p.matches(".gz"));
    assert_eq!(None, p.matches("gz"));
    assert_eq!(vec![".tar.gz"], tgz.get_extensions());
}

#[test]
fn extension_lengths_count_utf16_units() {
    let (mut p, r, mut text) = setup();
    p.add("*.\u{1F600}", &mut text, &r).unwrap();
    assert_eq!(Some(text.get_type()), p.matches("a.\u{1F600}"));
    assert_eq!(None, p.matches("\u{1F600}"));
}

#[test]
fn longer_glob_is_tried_first() {
    let (mut p, r, mut text) = setup();
    let mut html = MimeType::new(mt("text/html"));
    p.add("*.t?t", &mut text, &r).unwrap();
    p.add("*index*.t?t", &mut html, &r).unwrap();
    assert_eq!(Some(html.get_type()), p.matches("my-index.txt"));
    assert_eq!(Some(text.get_type()), p.matches("readme.tst"));
}

#[test]
fn glob_wildcards_stop_at_line_terminators() {
    let (mut p, r, mut text) = setup();
    p.add("a*b", &mut text, &r).unwrap();
    assert_eq!(Some(text.get_type()), p.matches("axyzb"));
    // Java's '.' excludes \n, \r, U+0085, U+2028, U+2029.
    for t in ["\n", "\r", "\u{85}", "\u{2028}", "\u{2029}"] {
        assert_eq!(None, p.matches(&format!("ax{t}b")), "{t:?}");
    }
}

#[test]
fn glob_brackets_are_literal() {
    // Quirk: '[' routes a pattern to the glob path, but compile() escapes it.
    let (mut p, r, mut text) = setup();
    p.add("*.[ch]", &mut text, &r).unwrap();
    assert_eq!(None, p.matches("x.c"));
    assert_eq!(Some(text.get_type()), p.matches("x.[ch]"));
}

#[test]
fn question_mark_matches_one_code_point() {
    let (mut p, r, mut text) = setup();
    p.add("?.x", &mut text, &r).unwrap();
    assert_eq!(Some(text.get_type()), p.matches("\u{1F600}.x"));
    assert_eq!(None, p.matches("ab.x"));
    assert_eq!(None, p.matches(".x"));
}

#[test]
fn java_regex_globs() {
    let (mut p, r, _) = setup();
    let mut rdf = MimeType::new(mt("application/rdf+xml"));
    p.add_with("^rdf$", true, &mut rdf, &r).unwrap();
    assert_eq!(Some(rdf.get_type()), p.matches("rdf"));
    assert_eq!(None, p.matches("rdf\n"));
    assert_eq!(None, p.matches("xrdf"));
    // A regex glob does not register an extension.
    assert!(rdf.get_extensions().is_empty());
    let mut any = MimeType::new(mt("text/x-any"));
    p.add_with("(?i)[a-z]+\\.LOG", true, &mut any, &r).unwrap();
    assert_eq!(Some(any.get_type()), p.matches("Server.log"));
    assert_eq!(None, p.matches("server.log.1"));
}

#[test]
fn conflicts_and_specializations() {
    let (mut p, mut r, mut text) = setup();
    let mut xml = MimeType::new(mt("application/xml"));
    let mut svg = MimeType::new(mt("image/svg+xml"));
    r.add_type(svg.get_type().clone());
    r.add_super_type(svg.get_type().clone(), xml.get_type().clone());

    p.add("*.xml", &mut svg, &r).unwrap();
    // Java replaces the previous type when the previous one specializes
    // the new one: the supertype wins.
    p.add("*.xml", &mut xml, &r).unwrap();
    assert_eq!(Some(xml.get_type()), p.matches("a.xml"));
    // A specialization (or the same type) afterwards is ignored...
    p.add("*.xml", &mut svg, &r).unwrap();
    p.add("*.xml", &mut xml, &r).unwrap();
    assert_eq!(Some(xml.get_type()), p.matches("a.xml"));
    // ...but still records the extension on the type.
    assert_eq!(vec![".xml"], svg.get_extensions());

    let err = p.add("*.xml", &mut text, &r).unwrap_err();
    assert_eq!("Conflicting extension pattern: .xml", err.to_string());
    assert_eq!(
        "org.apache.tika.mime.MimeTypeException",
        err.java_class_name()
    );
    assert!(err.is_tika_exception());
    // A rejected extension is not recorded on the type.
    assert!(text.get_extensions().is_empty());

    p.add("README", &mut xml, &r).unwrap();
    let err = p.add("README", &mut text, &r).unwrap_err();
    assert_eq!("Conflicting name pattern: README", err.to_string());

    p.add("x*", &mut xml, &r).unwrap();
    let err = p.add("x*", &mut text, &r).unwrap_err();
    assert_eq!("Conflicting glob pattern: \\Ax.*\\z", err.to_string());
}

#[test]
fn compile_escapes_regex_specials() {
    let (mut p, r, mut text) = setup();
    p.add("?.(a+b){1}|$^-", &mut text, &r).unwrap();
    assert_eq!(Some(text.get_type()), p.matches("q.(a+b){1}|$^-"));
    assert_eq!(None, p.matches("q.aab"));
}

// Java: PatternsTest#testExtensions
#[test]
fn test_extensions() {
    let full_types = tika_core::mime::MimeTypes::get_default_mime_types();
    let jpeg = full_types.for_name("image/jpeg").unwrap();

    assert_eq!(".jpg", jpeg.get_extension());

    let extensions = jpeg.get_extensions();
    assert!(extensions.len() > 1);
    assert!(extensions.iter().any(|e| e == ".jpg"));
    assert!(extensions.iter().any(|e| e == ".jpeg"));
}
