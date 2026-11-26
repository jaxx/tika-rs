// SPDX-License-Identifier: Apache-2.0

//! Tests for `MediaTypeRegistry`. Java has no dedicated test class; these pin
//! the rules in `MediaTypeRegistry#getSupertype` and `#normalize`.

use tika_core::mime::{MediaType, MediaTypeRegistry, OCTET_STREAM};

fn p(s: &str) -> MediaType {
    MediaType::parse(s).unwrap()
}

fn sup(r: &MediaTypeRegistry, s: &str) -> Option<String> {
    r.supertype(&p(s)).map(|t| t.to_string())
}

#[test]
fn implicit_supertypes() {
    let r = MediaTypeRegistry::new();
    assert_eq!(sup(&r, "image/svg+xml").as_deref(), Some("application/xml"));
    assert_eq!(
        sup(&r, "application/epub+zip").as_deref(),
        Some("application/zip")
    );
    assert_eq!(sup(&r, "text/html").as_deref(), Some("text/plain"));
    assert_eq!(
        sup(&r, "text/plain").as_deref(),
        Some("application/octet-stream")
    );
    // Java quirk: the "empty" rule looks at the top-level type only.
    assert_eq!(
        sup(&r, "x-empty/foo").as_deref(),
        Some("application/x-empty")
    );
    assert_eq!(
        sup(&r, "inode/x-empty").as_deref(),
        Some("application/octet-stream")
    );
    assert_eq!(
        sup(&r, "text/html; charset=UTF-8").as_deref(),
        Some("text/html")
    );
    assert_eq!(sup(&r, "application/octet-stream"), None);
}

#[test]
fn explicit_supertype_wins() {
    let mut r = MediaTypeRegistry::new();
    r.add_super_type(
        p("application/vnd.ms-excel"),
        p("application/x-tika-msoffice"),
    );
    assert_eq!(
        sup(&r, "application/vnd.ms-excel").as_deref(),
        Some("application/x-tika-msoffice")
    );
    assert!(r.is_specialization_of(&p("application/vnd.ms-excel"), &OCTET_STREAM));
    assert!(r.is_instance_of(
        &p("application/vnd.ms-excel"),
        &p("application/vnd.ms-excel")
    ));
    assert!(!r.is_specialization_of(
        &p("application/vnd.ms-excel"),
        &p("application/vnd.ms-excel")
    ));
    assert!(r.is_instance_of_str(
        "application/vnd.ms-excel",
        &p("application/x-tika-msoffice")
    ));
}

#[test]
fn aliases_normalize() {
    let mut r = MediaTypeRegistry::new();
    r.add_type(p("text/x-java-source"));
    r.add_alias(p("text/x-java-source"), p("text/x-java"));
    assert_eq!(
        "text/x-java-source",
        r.normalize(&p("text/x-java")).to_string()
    );
    assert_eq!(
        "text/x-java-source; charset=UTF-8",
        r.normalize(&p("text/x-java; charset=UTF-8")).to_string()
    );
    assert_eq!("text/unknown", r.normalize(&p("text/unknown")).to_string());
    let aliases: Vec<String> = r
        .aliases(&p("text/x-java-source"))
        .into_iter()
        .map(|t| t.to_string())
        .collect();
    assert_eq!(aliases, ["text/x-java"]);
    assert_eq!(r.types().len(), 1);
}

#[test]
fn child_types() {
    let mut r = MediaTypeRegistry::new();
    r.add_super_type(p("b/b"), p("a/a"));
    r.add_super_type(p("c/c"), p("a/a"));
    r.add_super_type(p("d/d"), p("b/b"));
    let kids: Vec<String> = r
        .child_types(&p("a/a"))
        .into_iter()
        .map(|t| t.to_string())
        .collect();
    assert_eq!(kids, ["b/b", "c/c"]);
}
