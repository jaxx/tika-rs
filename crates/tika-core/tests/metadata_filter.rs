// SPDX-License-Identifier: Apache-2.0

//! The `metadata.filter` classes with no Java test. Every expectation
//! was produced by the Tika 4 jar on JDK 21 (a probe running the same
//! cases), so these pin Java's behaviour, `HashSet` getter order included.

use std::collections::BTreeMap;
use std::sync::Arc;

use tika_core::metadata::filter::{
    CaptureGroupMetadataFilter, CaptureGroupMetadataFilterConfig,
    ClearByAttachmentTypeMetadataFilter, CompositeMetadataFilter, DateNormalizingMetadataFilter,
    DefaultMetadataFilter, ExcludeFieldMetadataFilter, FieldNameMappingFilter,
    GeoPointMetadataFilter, IncludeFieldMetadataFilter, MetadataFilter, NoOpFilter,
    RemoveByMimeMetadataFilter,
};
use tika_core::metadata::{Metadata, http_headers, office, tika_core_properties as tcp};

fn base() -> Metadata {
    let mut m = Metadata::new();
    m.set_str("a", "1");
    m.add_str("b", "2");
    m.add_str("b", "3");
    m.set_str("c", "x-AB12-y AB34");
    m.set(&tcp::LATITUDE, "12.5");
    m.set(&tcp::LONGITUDE, "-3.25");
    m
}

/// Java's probe output: the names sorted, each with its values.
fn show(m: &Metadata) -> String {
    let t: BTreeMap<&str, String> = m
        .names()
        .map(|n| (n, format!("[{}]", m.get_values(n).join(", "))))
        .collect();
    let entries: Vec<String> = t.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{{{}}}", entries.join(", "))
}

fn run(filter: &dyn MetadataFilter, m: Metadata) -> String {
    let mut list = vec![m];
    filter.filter_list(&mut list).unwrap();
    show(&list[0])
}

#[test]
fn include_and_exclude() {
    let include = IncludeFieldMetadataFilter::with_include(["a", "c", "zz"]);
    assert_eq!("{a=[1], c=[x-AB12-y AB34]}", run(&include, base()));
    assert_eq!("{}", run(&IncludeFieldMetadataFilter::new(), base()));
    let exclude = ExcludeFieldMetadataFilter::with_exclude(["b", "geo:lat", "zz"]);
    assert_eq!(
        "{a=[1], c=[x-AB12-y AB34], geo:long=[-3.25]}",
        run(&exclude, base())
    );
}

#[test]
fn field_name_mapping() {
    let mut f = FieldNameMappingFilter::new();
    f.set_mappings(&[("b", "B"), ("a", "c")]);
    // `a` lands on `c`, which is then removed as unmapped
    assert_eq!("{B=[2, 3]}", run(&f, base()));
    f.set_exclude_unmapped(false);
    assert_eq!(
        "{B=[2, 3], c=[x-AB12-y AB34, 1], geo:lat=[12.5], geo:long=[-3.25]}",
        run(&f, base())
    );
    assert_eq!(
        "FieldNameMappingFilter{mappings={b=B, a=c}, excludeUnmapped=false}",
        f.to_string()
    );
}

#[test]
fn geo_point() {
    let f = GeoPointMetadataFilter::new();
    assert_eq!("location", f.get_geo_point_field_name());
    assert_eq!(
        "{a=[1], b=[2, 3], c=[x-AB12-y AB34], geo:lat=[12.5], geo:long=[-3.25], \
         location=[12.5,-3.25]}",
        run(&f, base())
    );
    let mut empty = base();
    empty.set(&tcp::LONGITUDE, "");
    assert!(!run(&f, empty).contains("location"));
}

fn capture(regex: &str, source: &str, target: &str) -> CaptureGroupMetadataFilter {
    let mut f = CaptureGroupMetadataFilter::new();
    f.set_regex(regex);
    f.set_source_field(source);
    f.set_target_field(target);
    f.initialize().unwrap();
    f
}

#[test]
fn capture_group() {
    let rest = "b=[2, 3], c=[x-AB12-y AB34], geo:lat=[12.5], geo:long=[-3.25]";
    assert_eq!(
        format!("{{a=[1], {rest}, t=[12]}}"),
        run(&capture("AB([0-9]+)", "c", "t"), base()),
        "the first group of the first match"
    );
    assert_eq!(
        "{a=[1], b=[2, 3], c=[x], geo:lat=[12.5], geo:long=[-3.25]}",
        run(&capture("(x)|(y)", "c", "c"), base()),
        "the source overwritten"
    );
    assert_eq!(
        format!("{{{rest}}}"),
        run(&capture("x|(q)", "c", "a"), base()),
        "a group that took no part removes the target"
    );
    assert_eq!(
        format!("{{a=[1], {rest}}}"),
        run(&capture("nomatch(.)", "b", "a"), base())
    );
}

#[test]
fn capture_group_validation() {
    let mut f = CaptureGroupMetadataFilter::new();
    f.set_regex("(");
    f.set_source_field("a");
    f.set_target_field("b");
    let e = f.initialize().unwrap_err();
    assert_eq!("Couldn't parse regex", e.to_string());
    f.set_regex("x");
    f.set_source_field(" ");
    assert_eq!(
        "Must specify a 'sourceField'",
        f.initialize().unwrap_err().to_string()
    );
    // the Config constructor checks the fields before the regex
    let e = CaptureGroupMetadataFilter::from_config(CaptureGroupMetadataFilterConfig {
        regex: Some("(".into()),
        source_field: Some("a".into()),
        target_field: None,
    })
    .unwrap_err();
    assert_eq!("Must specify a 'targetField'", e.to_string());
}

#[test]
fn clear_by_attachment_type() {
    let mut f = ClearByAttachmentTypeMetadataFilter::new();
    f.set_types(&["INLINE", "MACRO"]).unwrap();
    let mut inline = base();
    inline.set(&tcp::EMBEDDED_RESOURCE_TYPE, "INLINE");
    assert_eq!("{}", run(&f, inline));
    let mut attachment = base();
    attachment.set(&tcp::EMBEDDED_RESOURCE_TYPE, "ATTACHMENT");
    assert!(run(&f, attachment).contains("tk:embedded-resource-type=[ATTACHMENT]"));
    assert_eq!(vec!["MACRO", "INLINE"], f.get_types());
    assert_eq!(
        "I'm sorry. I regret I don't recognise inline. I do recognize the following \
         (case-sensitive):INLINE, ATTACHMENT, MACRO, METADATA, FONT, THUMBNAIL, RENDERING, \
         VERSION, ALTERNATE_FORMAT_CHUNK",
        f.set_types(&["inline"]).unwrap_err().to_string()
    );
}

#[test]
fn remove_by_mime() {
    let f = RemoveByMimeMetadataFilter::with_mimes(["image/png", "text/plain"]);
    let mut list: Vec<Metadata> = [
        "image/png",
        "text/plain; charset=UTF-8",
        "IMAGE/PNG",
        "application/pdf",
        "not a type",
    ]
    .iter()
    .map(|ct| {
        let mut m = Metadata::new();
        m.set(&http_headers::CONTENT_TYPE, *ct);
        m
    })
    .collect();
    list.push(Metadata::new());
    f.filter_list(&mut list).unwrap();
    let left: Vec<Option<&str>> = list
        .iter()
        .map(|m| m.get(&http_headers::CONTENT_TYPE))
        .collect();
    assert_eq!(
        vec![Some("application/pdf"), Some("not a type"), None],
        left
    );
}

#[test]
fn getters_in_java_hash_set_order() {
    let include = IncludeFieldMetadataFilter::with_include([
        "dc:title",
        "b",
        "a",
        "tk:content",
        "zz",
        "meta:author",
    ]);
    assert_eq!(
        vec!["zz", "a", "b", "meta:author", "dc:title", "tk:content"],
        include.get_include()
    );
    let mimes =
        RemoveByMimeMetadataFilter::with_mimes(["image/png", "text/plain", "application/pdf"]);
    assert_eq!(
        vec!["image/png", "application/pdf", "text/plain"],
        mimes.get_mimes()
    );
}

#[test]
fn composite_and_default() {
    let composite = CompositeMetadataFilter::with_filters(vec![
        Arc::new(IncludeFieldMetadataFilter::with_include(["a", "b"])),
        Arc::new(ExcludeFieldMetadataFilter::with_exclude(["a"])),
    ]);
    assert_eq!("{b=[2, 3]}", run(&composite, base()));
    assert_eq!(
        "{a=[1], b=[2, 3], c=[x-AB12-y AB34], geo:lat=[12.5], geo:long=[-3.25]}",
        { run(&NoOpFilter::NOOP_FILTER, base()) }
    );
    assert_eq!(
        "CompositeMetadataListFilter{filters=[org.apache.tika.metadata.filter.NoOpFilter]}",
        CompositeMetadataFilter::with_filters(vec![Arc::new(NoOpFilter)]).to_string()
    );
    // tika-core registers NoOpFilter alone; the jar's other modules add
    // theirs (TikaEvalMetadataFilter, CharSoupMetadataFilter), and the sort
    // puts non-Tika classes first, then by name
    let names: Vec<String> = DefaultMetadataFilter::new()
        .get_filters()
        .iter()
        .map(|f| f.class_name().to_string())
        .collect();
    assert_eq!(vec!["org.apache.tika.metadata.filter.NoOpFilter"], names);
}

fn dates(zone: &str) -> String {
    let mut f = DateNormalizingMetadataFilter::new();
    f.set_default_time_zone(zone).unwrap();
    let mut m = Metadata::new();
    m.set(&tcp::CREATED, "2020-06-15T10:00:00");
    for v in ["2019", "2019-06-15", "garbage", "2020-06-15T10:00:00+03:00"] {
        m.add(&tcp::SIGNATURE_DATE, v);
    }
    m.set_str("dc:title", "2020-01-01");
    let mut list = vec![m];
    f.filter_list(&mut list).unwrap();
    let m = &list[0];
    format!(
        "{} | {} | [{}] | {}",
        f.get_default_time_zone(),
        m.get(&tcp::CREATED).unwrap(),
        m.get_values(&tcp::SIGNATURE_DATE).join(", "),
        m.get("dc:title").unwrap()
    )
}

#[test]
fn date_normalizing() {
    let tail = "garbage, 2020-06-15T07:00:00Z] | 2020-01-01";
    for (zone, expected) in [
        (
            "UTC",
            "UTC | 2020-06-15T10:00:00Z | [2019-01-01T12:00:00Z, 2019-06-15T12:00:00Z",
        ),
        (
            "Z",
            "UTC | 2020-06-15T10:00:00Z | [2019-01-01T12:00:00Z, 2019-06-15T12:00:00Z",
        ),
        (
            "GMT",
            "GMT | 2020-06-15T10:00:00Z | [2019-01-01T12:00:00Z, 2019-06-15T12:00:00Z",
        ),
        (
            "UT",
            "GMT | 2020-06-15T10:00:00Z | [2019-01-01T12:00:00Z, 2019-06-15T12:00:00Z",
        ),
        (
            "+02:00",
            "GMT+02:00 | 2020-06-15T08:00:00Z | [2019-01-01T10:00:00Z, 2019-06-15T10:00:00Z",
        ),
        (
            "-05:30",
            "GMT-05:30 | 2020-06-15T15:30:00Z | [2019-01-01T17:30:00Z, 2019-06-15T17:30:00Z",
        ),
        (
            "+2",
            "GMT+02:00 | 2020-06-15T08:00:00Z | [2019-01-01T10:00:00Z, 2019-06-15T10:00:00Z",
        ),
        (
            "+0230",
            "GMT+02:30 | 2020-06-15T07:30:00Z | [2019-01-01T09:30:00Z, 2019-06-15T09:30:00Z",
        ),
        (
            "UTC+01:00",
            "GMT+01:00 | 2020-06-15T09:00:00Z | [2019-01-01T11:00:00Z, 2019-06-15T11:00:00Z",
        ),
        (
            "GMT+1",
            "GMT+01:00 | 2020-06-15T09:00:00Z | [2019-01-01T11:00:00Z, 2019-06-15T11:00:00Z",
        ),
        (
            "GMT-03:00",
            "GMT-03:00 | 2020-06-15T13:00:00Z | [2019-01-01T15:00:00Z, 2019-06-15T15:00:00Z",
        ),
        (
            "UT+5",
            "GMT+05:00 | 2020-06-15T05:00:00Z | [2019-01-01T07:00:00Z, 2019-06-15T07:00:00Z",
        ),
        (
            "Etc/GMT+3",
            "Etc/GMT+3 | 2020-06-15T13:00:00Z | [2019-01-01T15:00:00Z, 2019-06-15T15:00:00Z",
        ),
    ] {
        assert_eq!(format!("{expected}, {tail}"), dates(zone), "{zone}");
    }
}

#[test]
fn date_normalizing_zone_ids() {
    let id = |zone: &str| {
        let mut f = DateNormalizingMetadataFilter::new();
        f.set_default_time_zone(zone)
            .map(|_| f.get_default_time_zone().to_string())
    };
    for (zone, expected) in [
        ("+00:00", "UTC"),
        ("-00:00", "UTC"),
        ("UTC+0", "UTC"),
        ("GMT+00:00", "GMT"),
        ("UTC-00:00", "UTC"),
        ("+01:00:30", "GMT+01:00:30"),
        ("UTC+01:00:30", "GMT+01:00:30"),
        ("+18:00", "GMT+18:00"),
        ("-18:00", "GMT-18:00"),
        ("+01", "GMT+01:00"),
        ("UTC+01", "GMT+01:00"),
        ("Etc/UTC", "Etc/UTC"),
    ] {
        assert_eq!(expected, id(zone).unwrap(), "{zone}");
    }
    for (zone, message) in [
        ("nope", "Unknown time-zone ID: nope"),
        (
            "+19:00",
            "Zone offset hours not in valid range: value 19 is not in the range -18 to 18",
        ),
        ("utc", "Unknown time-zone ID: utc"),
        ("UTC+", "Invalid ID for offset-based ZoneId: UTC+"),
        ("GMT+1:00", "Invalid ID for offset-based ZoneId: GMT+1:00"),
        (
            "+1:00",
            "Invalid ID for ZoneOffset, non numeric characters found: +1:00",
        ),
        (
            "utc+01:00",
            "Invalid ID for region-based ZoneId, invalid format: utc+01:00",
        ),
        (
            "+01:0",
            "Invalid ID for ZoneOffset, non numeric characters found: +01:0",
        ),
        ("+010", "Invalid ID for ZoneOffset, invalid format: +010"),
    ] {
        let e = id(zone).unwrap_err().to_string();
        assert!(e.starts_with(message), "{zone}: {e}");
    }
    // a region with daylight-saving rules needs the tz database
    assert!(id("Europe/Tallinn").is_err());
}

#[test]
fn date_normalizing_values() {
    let f = DateNormalizingMetadataFilter::new();
    let mut m = Metadata::new();
    m.set(&tcp::CREATED, "2020-06-15T10:00:00.123+05:00");
    m.set(&office::SAVE_DATE, "  2021-02-03  ");
    m.set(&tcp::METADATA_DATE, "0001-01-01T00:00:00");
    m.set_str("custom:x", "2020");
    let mut list = vec![m];
    f.filter_list(&mut list).unwrap();
    let m = &list[0];
    assert_eq!(Some("2020-06-15T05:00:00Z"), m.get(&tcp::CREATED));
    assert_eq!(Some("2021-02-03T12:00:00Z"), m.get(&office::SAVE_DATE));
    assert_eq!(
        Some("0001-01-01T00:00:00"),
        m.get(&tcp::METADATA_DATE),
        "out of bounds: left"
    );
    assert_eq!(Some("2020"), m.get("custom:x"), "not a DATE property");
}
