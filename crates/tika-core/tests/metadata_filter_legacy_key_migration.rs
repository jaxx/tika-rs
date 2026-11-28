// SPDX-License-Identifier: Apache-2.0

//! Port of `LegacyKeyMigrationFilterTest`.

use tika_core::metadata::Metadata;
use tika_core::metadata::filter::{
    Direction, LegacyKeyMigrationFilter, LegacyKeyMigrationFilterConfig, MetadataFilter,
};

fn bundled(direction: Direction) -> LegacyKeyMigrationFilter {
    LegacyKeyMigrationFilter::from_config(LegacyKeyMigrationFilterConfig {
        direction,
        table: None,
    })
    .unwrap()
}

fn table<'a>(rows: &[(&'a str, &'a str)], direction: Direction) -> LegacyKeyMigrationFilter {
    LegacyKeyMigrationFilter::from_table(rows.iter().map(|&(a, b)| (a, Some(b))), direction)
}

fn apply(f: &LegacyKeyMigrationFilter, m: &mut Metadata) {
    let mut list = vec![std::mem::take(m)];
    f.filter_list(&mut list).unwrap();
    *m = list.pop().unwrap();
}

// Java: LegacyKeyMigrationFilterTest#egressRenamesAndPassesThrough
#[test]
fn egress_renames_and_passes_through() {
    let f = table(
        &[("pdf:hasMarkedContent", "pdf:has-marked-content")],
        Direction::V4ToV3,
    );
    let mut m = Metadata::new();
    m.set_str("pdf:has-marked-content", "true");
    m.set_str("dc:title", "Hello");
    apply(&f, &mut m);
    assert_eq!(Some("true"), m.get("pdf:hasMarkedContent"));
    assert_eq!(None, m.get("pdf:has-marked-content"));
    assert_eq!(Some("Hello"), m.get("dc:title"));
}

// Java: LegacyKeyMigrationFilterTest#egressWritesReservedTarget
#[test]
fn egress_writes_reserved_target() {
    let f = table(&[("X-TIKA:Parsed-By", "tk:parsed-by")], Direction::V4ToV3);
    let mut m = Metadata::new();
    m.set_trusted("tk:parsed-by", "org.apache.tika.parser.DefaultParser");
    apply(&f, &mut m);
    assert_eq!(
        Some("org.apache.tika.parser.DefaultParser"),
        m.get("X-TIKA:Parsed-By")
    );
    assert_eq!(None, m.get("tk:parsed-by"));
}

// Java: LegacyKeyMigrationFilterTest#ingestDropsRemovedKeysAndRenames
#[test]
fn ingest_drops_removed_keys_and_renames() {
    let f = table(
        &[
            ("pst:folderPath", "DROPPED"),
            ("pdf:hasMarkedContent", "pdf:has-marked-content"),
        ],
        Direction::V3ToV4,
    );
    let mut m = Metadata::new();
    m.set_str("pst:folderPath", "/Inbox/Sub");
    m.set_str("pdf:hasMarkedContent", "true");
    apply(&f, &mut m);
    assert_eq!(None, m.get("pst:folderPath"));
    assert_eq!(Some("true"), m.get("pdf:has-marked-content"));
}

// Java: LegacyKeyMigrationFilterTest#multiValuedKeysArePreserved
#[test]
fn multi_valued_keys_are_preserved() {
    let f = table(
        &[("meta:mapi-importance", "mapi:importance")],
        Direction::V4ToV3,
    );
    let mut m = Metadata::new();
    m.add_str("mapi:importance", "1");
    m.add_str("mapi:importance", "2");
    apply(&f, &mut m);
    assert_eq!(["1", "2"], m.get_values("meta:mapi-importance"));
}

// Java: LegacyKeyMigrationFilterTest#emptyTableIsNoOp
#[test]
fn empty_table_is_no_op() {
    let f = table(&[], Direction::V4ToV3);
    let mut m = Metadata::new();
    m.set_str("dc:title", "Hello");
    apply(&f, &mut m);
    assert_eq!(Some("Hello"), m.get("dc:title"));
}

// Java: LegacyKeyMigrationFilterTest#loadsBundledTableAndRewritesRealKeys
#[test]
fn loads_bundled_table_and_rewrites_real_keys() {
    let f = LegacyKeyMigrationFilter::new();
    let mut m = Metadata::new();
    m.set_trusted("tk:content", "hello");
    m.set_str("message:from-email", "a@b.com");
    apply(&f, &mut m);
    assert_eq!(Some("hello"), m.get("X-TIKA:content"));
    assert_eq!(None, m.get("tk:content"));
    assert_eq!(Some("a@b.com"), m.get("Message:From-Email"));
}

// Java: LegacyKeyMigrationFilterTest#digestPrefixRuleEgress
#[test]
fn digest_prefix_rule_egress() {
    let f = table(&[], Direction::V4ToV3);
    let mut m = Metadata::new();
    m.set_trusted("tk:digest:SHA-256", "abc");
    m.set_trusted("tk:digest:SHA-256:BASE32", "def");
    m.set_trusted("tk:digest:MD5", "ghi");
    apply(&f, &mut m);
    assert_eq!(Some("abc"), m.get("X-TIKA:digest:SHA256"));
    assert_eq!(Some("def"), m.get("X-TIKA:digest:SHA256:BASE32"));
    assert_eq!(Some("ghi"), m.get("X-TIKA:digest:MD5"));
    assert_eq!(None, m.get("tk:digest:SHA-256"));
}

// Java: LegacyKeyMigrationFilterTest#digestPrefixRuleIngest
#[test]
fn digest_prefix_rule_ingest() {
    let f = table(&[], Direction::V3ToV4);
    let mut m = Metadata::new();
    m.set_trusted("X-TIKA:digest:SHA3_512", "z");
    apply(&f, &mut m);
    assert_eq!(Some("z"), m.get("tk:digest:SHA3-512"));
    assert_eq!(None, m.get("X-TIKA:digest:SHA3_512"));
}

const EGRESS_ROWS: [[&str; 3]; 22] = [
    ["ner:PERSON", "NER_PERSON", "John McKay"],
    ["ner:WEEK_DAY", "NER_WEEK_DAY", "Sunday"],
    ["envi:lat/lon", "envi.lat/lon", "36.79, -108.48"],
    ["ogg:streams-total", "streams-total", "2"],
    ["iso19115:keywords:2", "Keywords 2", "climate"],
    ["iso19115:keywords-type:2", "KeywordsType 2", "theme"],
    [
        "iso19115:thesaurus-name-title:2",
        "ThesaurusNameTitle 2",
        "GCMD",
    ],
    [
        "iso19115:thesaurus-name-alternative-title:2",
        "ThesaurusNameAlternativeTitle 2",
        "GCMD Keywords",
    ],
    ["geotopic:alt-name1", "Optional_NAME1", "United States"],
    ["geotopic:alt-longitude12", "Optional_LONGITUDE12", "-98.5"],
    ["iwork:document-id", "iworks:document-id", "ABC-123"],
    ["dif:DIF-Entry_ID", "DIF-Entry_ID", "e-42"],
    ["mdb-prop:Title", "MDB_PROP:Title", "My DB"],
    ["mdb-user-prop:Owner", "MDB_USER_PROP:Owner", "me"],
    [
        "mdb-summary-prop:Company",
        "MDB_SUMMARY_PROP:Company",
        "ACME",
    ],
    ["hdf:GRingPointLatitude", "GRingPointLatitude", "1.0 2.0"],
    ["netcdf:project_id", "project_id", "IPCC"],
    ["gdal:NETCDF_VARNAME", "NETCDF_VARNAME", "tasmax"],
    ["isatab:Study Title", "Study Title", "Mouse study"],
    [
        "mp4:com.apple.quicktime.author",
        "com.apple.quicktime.author",
        "someone",
    ],
    ["network:geo:lat", "geo:lat", "36.4"],
    ["audio:x-vendor-extension", "x-vendor-extension", "v"],
];

const INGEST_ROWS: [[&str; 3]; 10] = [
    ["NER_LOCATION", "ner:LOCATION", "Los Angeles"],
    ["envi.samples", "envi:samples", "2400"],
    ["streams-vorbis", "ogg:streams-vorbis", "1"],
    ["Keywords 3", "iso19115:keywords:3", "ocean"],
    ["Optional_LATITUDE1", "geotopic:alt-latitude1", "39.76"],
    ["iworks:document-id", "iwork:document-id", "ABC-123"],
    ["DIF-Entry_ID", "dif:DIF-Entry_ID", "e-42"],
    ["MDB_PROP:Title", "mdb-prop:Title", "My DB"],
    ["MDB_USER_PROP:Owner", "mdb-user-prop:Owner", "me"],
    [
        "MDB_SUMMARY_PROP:Company",
        "mdb-summary-prop:Company",
        "ACME",
    ],
];

const INGEST_PASSTHROUGH_KEYS: [&str; 8] = [
    "GRingPointLatitude",
    "project_id",
    "Study Title",
    "com.apple.quicktime.author",
    "x-vendor-extension",
    "File-Type-Description",
    "version",
    "Password",
];

fn assert_migrates(direction: Direction, from: &str, to: &str, value: &str) {
    let f = table(&[], direction);
    let mut m = Metadata::new();
    m.set_str(from, value);
    apply(&f, &mut m);
    assert_eq!(Some(value), m.get(to), "{from} -> {to}");
    assert_eq!(None, m.get(from), "{from} should be removed");
}

// Java: LegacyKeyMigrationFilterTest#prefixRuleFamiliesEgress
#[test]
fn prefix_rule_families_egress() {
    for [from, to, value] in EGRESS_ROWS {
        assert_migrates(Direction::V4ToV3, from, to, value);
    }
}

// Java: LegacyKeyMigrationFilterTest#prefixRuleFamiliesIngest
#[test]
fn prefix_rule_families_ingest() {
    for [from, to, value] in INGEST_ROWS {
        assert_migrates(Direction::V3ToV4, from, to, value);
    }
}

// Java: LegacyKeyMigrationFilterTest#bareFamilyKeysPassThroughOnIngest
#[test]
fn bare_family_keys_pass_through_on_ingest() {
    let f = bundled(Direction::V3ToV4);
    let mut m = Metadata::new();
    for key in INGEST_PASSTHROUGH_KEYS {
        m.set_str(key, "v");
    }
    apply(&f, &mut m);
    for key in INGEST_PASSTHROUGH_KEYS {
        assert_eq!(
            Some("v"),
            m.get(key),
            "{key} must pass through unchanged on ingest"
        );
    }
}

// Java: LegacyKeyMigrationFilterTest#bundledTableEndToEnd
#[test]
fn bundled_table_end_to_end() {
    let egress = LegacyKeyMigrationFilter::new();
    let mut m = Metadata::new();
    m.set_str("hdf:file-type-description", "HDF5");
    m.set_str("mp3:version", "MPEG 3 Layer III");
    m.set_str("mdb:password", "s3cret");
    m.set_str("grobid:tei:abstract", "text");
    apply(&egress, &mut m);
    assert_eq!(Some("HDF5"), m.get("File-Type-Description"));
    assert_eq!(Some("MPEG 3 Layer III"), m.get("version"));
    assert_eq!(Some("s3cret"), m.get("Password"));
    assert_eq!(Some("text"), m.get("grobid:header_Abstract"));
    assert_eq!(None, m.get("hdf:file-type-description"));

    let mut m2 = Metadata::new();
    m2.set_str("netcdf:file-type-description", "NetCDF-4");
    m2.set_str("ogg:codec-version", "Theora 3.2.1");
    apply(&egress, &mut m2);
    assert_eq!(Some("NetCDF-4"), m2.get("File-Type-Description"));
    assert_eq!(Some("Theora 3.2.1"), m2.get("version"));

    let ingest = bundled(Direction::V3ToV4);
    let mut m3 = Metadata::new();
    m3.set_str("grobid:header_Title", "A Paper");
    m3.set_str("Title", "not grobid's");
    m3.set_str("AccessContraints ", "restricted");
    apply(&ingest, &mut m3);
    assert_eq!(Some("A Paper"), m3.get("grobid:tei:title"));
    assert_eq!(Some("not grobid's"), m3.get("Title"));
    assert_eq!(Some("restricted"), m3.get("iso19115:access-constraints"));
    assert_eq!(None, m3.get("grobid:header_Title"));
    assert_eq!(None, m3.get("AccessContraints "));
}

// Java: LegacyKeyMigrationFilterTest#testBareMailKeysBridgeBothDirections
#[test]
fn test_bare_mail_keys_bridge_both_directions() {
    let ingest = bundled(Direction::V3ToV4);
    let mut input = Metadata::new();
    for (k, v) in [
        ("Message-To", "to@example.com"),
        ("Message-From", "from@example.com"),
        ("Message-Cc", "cc@example.com"),
        ("Message-Bcc", "bcc@example.com"),
        ("Message-Recipient-Address", "rcpt@example.com"),
        ("Multipart-Boundary", "----=_Part_0"),
        ("Multipart-Subtype", "mixed"),
    ] {
        input.set_str(k, v);
    }
    apply(&ingest, &mut input);
    assert_eq!(Some("to@example.com"), input.get("message:to"));
    assert_eq!(Some("from@example.com"), input.get("message:from"));
    assert_eq!(Some("cc@example.com"), input.get("message:cc"));
    assert_eq!(Some("bcc@example.com"), input.get("message:bcc"));
    assert_eq!(
        Some("rcpt@example.com"),
        input.get("message:recipient-address")
    );
    assert_eq!(Some("----=_Part_0"), input.get("multipart:boundary"));
    assert_eq!(Some("mixed"), input.get("multipart:subtype"));
    assert_eq!(None, input.get("Message-To"));
    assert_eq!(None, input.get("Multipart-Boundary"));

    let egress = bundled(Direction::V4ToV3);
    let mut out = Metadata::new();
    out.set_str("message:to", "to@example.com");
    out.set_str("multipart:subtype", "mixed");
    apply(&egress, &mut out);
    assert_eq!(Some("to@example.com"), out.get("Message-To"));
    assert_eq!(Some("mixed"), out.get("Multipart-Subtype"));
    assert_eq!(None, out.get("message:to"));
}

// Java: LegacyKeyMigrationFilterTest#testOpenVocabularyPrefixFamiliesBridge
#[test]
fn test_open_vocabulary_prefix_families_bridge() {
    let egress = bundled(Direction::V4ToV3);
    let mut out = Metadata::new();
    out.set_str("html:og:description", "a page");
    out.set_str("html:scriptSrc", "https://example.com/x.js");
    out.set_str("img:Image Description", "t1");
    out.set_str("message:raw-header:X-Originating-IP", "10.0.0.1");
    out.set_str("rtf:pict:wmetafile", "8");
    out.set_str("icc:Blue Colorant", "(0.1, 0.2, 0.3)");
    out.set_str("mbox:from", "someone@example.com");
    apply(&egress, &mut out);
    assert_eq!(Some("a page"), out.get("og:description"));
    assert_eq!(
        Some("https://example.com/x.js"),
        out.get("html_meta:scriptSrc")
    );
    assert_eq!(Some("t1"), out.get("Image Description"));
    assert_eq!(
        Some("10.0.0.1"),
        out.get("Message:Raw-Header:X-Originating-IP")
    );
    assert_eq!(Some("8"), out.get("rtf_pict:wmetafile"));
    assert_eq!(Some("(0.1, 0.2, 0.3)"), out.get("ICC:Blue Colorant"));
    assert_eq!(Some("someone@example.com"), out.get("MboxParser-from"));
    assert_eq!(None, out.get("html:og:description"));
    assert_eq!(None, out.get("html:scriptSrc"));
    assert_eq!(None, out.get("img:Image Description"));
    assert_eq!(None, out.get("mbox:from"));

    let ingest = bundled(Direction::V3ToV4);
    let mut input = Metadata::new();
    input.set_str("html_meta:scriptSrc", "https://example.com/x.js");
    input.set_str("Message:Raw-Header:X-Originating-IP", "10.0.0.1");
    input.set_str("rtf_pict:wmetafile", "8");
    input.set_str("ICC:Blue Colorant", "(0.1, 0.2, 0.3)");
    input.set_str("MboxParser-from", "someone@example.com");
    input.set_str("og:description", "a page");
    input.set_str("Image Description", "t1");
    apply(&ingest, &mut input);
    assert_eq!(
        Some("https://example.com/x.js"),
        input.get("html:scriptSrc")
    );
    assert_eq!(
        Some("10.0.0.1"),
        input.get("message:raw-header:X-Originating-IP")
    );
    assert_eq!(Some("8"), input.get("rtf:pict:wmetafile"));
    assert_eq!(Some("(0.1, 0.2, 0.3)"), input.get("icc:Blue Colorant"));
    assert_eq!(Some("someone@example.com"), input.get("mbox:from"));
    assert_eq!(Some("a page"), input.get("og:description"));
    assert_eq!(Some("t1"), input.get("Image Description"));
    assert_eq!(None, input.get("ICC:Blue Colorant"));
    assert_eq!(None, input.get("MboxParser-from"));
}
