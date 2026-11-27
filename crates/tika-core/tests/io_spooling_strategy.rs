// SPDX-License-Identifier: Apache-2.0

//! Tests for `SpoolingStrategy`. Java has no test class; these pin the rules
//! in `SpoolingStrategy#shouldSpool` and `#matchesSpoolType`.

use std::collections::HashSet;
use std::sync::Arc;

use tika_core::io::{SpoolingStrategy, TikaInputStream};
use tika_core::java::io::ByteArrayInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::{MediaType, MediaTypeRegistry};

fn p(s: &str) -> MediaType {
    MediaType::parse(s).unwrap()
}

fn spools(s: &SpoolingStrategy, t: &str) -> bool {
    s.should_spool(None, &Metadata::new(), Some(&p(t)))
}

#[test]
fn default_types_and_base_type_match() {
    let s = SpoolingStrategy::default();
    assert_eq!(4, s.spool_types().len());
    for t in [
        "application/zip",
        "application/x-tika-msoffice",
        "application/x-bplist",
        "application/pdf",
    ] {
        assert!(spools(&s, t), "{t}");
    }
    assert!(
        spools(&s, "application/pdf; version=1.7"),
        "parameters are ignored"
    );
    assert!(!spools(&s, "text/plain"));
    assert!(
        !s.should_spool(None, &Metadata::new(), None),
        "no type, no spool"
    );
}

#[test]
fn a_stream_with_a_file_is_never_spooled() {
    let s = SpoolingStrategy::default();
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(b"PK".to_vec()));
    let zip = p("application/zip");
    assert!(s.should_spool(Some(&tis), &Metadata::new(), Some(&zip)));
    tis.get_path().unwrap();
    assert!(!s.should_spool(Some(&tis), &Metadata::new(), Some(&zip)));
}

#[test]
fn specializations_need_a_registry() {
    let mut registry = MediaTypeRegistry::new();
    registry.add_super_type(p("application/vnd.example+zip"), p("application/zip"));
    let mut s = SpoolingStrategy::default();
    assert!(!spools(&s, "application/vnd.example+zip"));
    s.set_media_type_registry(Some(Arc::new(registry)));
    assert!(spools(&s, "application/vnd.example+zip"));
}

#[test]
fn null_spool_types_clear_the_set() {
    let mut s = SpoolingStrategy::default();
    s.set_spool_types(Some(HashSet::from([p("text/plain")])));
    assert!(spools(&s, "text/plain"));
    assert!(!spools(&s, "application/zip"));
    s.set_spool_types(None);
    assert!(s.spool_types().is_empty());
    assert!(!spools(&s, "text/plain"));
}
