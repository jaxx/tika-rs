// SPDX-License-Identifier: Apache-2.0

//! Parity with Java's rmeta goldens for `tika-parser-pkg-module`'s test
//! documents (`golden/tika-parser-pkg-module/rmeta`): the parse
//! `GoldenGen` runs — `TikaLoader.loadAutoDetectParser()` (an
//! `AutoDetectParser` over the default parser), a `RecursiveParserWrapper`
//! with an XML handler — over the CLI's parsers and encoding detectors.

use std::collections::BTreeMap;
use std::sync::Arc;

use tika_cli::{default_detectors, default_encoding_detectors, default_parsers};
use tika_core::detect::{DefaultDetector, DefaultEncodingDetector};
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::{
    AutoDetectParser, DefaultParser, ParseContext, Parser, RecursiveParserWrapper,
};
use tika_core::sax::{BasicContentHandlerFactory, HandlerType, RecursiveParserWrapperHandler};
use tika_serialization::JsonMetadataList;

const CORPUS: &str = "tika-parser-pkg-module";

/// Documents that differ from Java, each with its reason.
const PENDING: &[(&str, &str)] = &[
    (
        "TIKA-216.tgz",
        "zip bomb: Java surfaces the SecureSAXException as TIKA-237 from DefaultParser at every level (it is tagged twice on its way up); tika-core reports the SecureSAXException itself",
    ),
    ("droste.zip", "ZipParser (the next pkg-module slice)"),
    ("full_encrypted.7z", "SevenZParser"),
    ("gbk.zip", "ZipParser (the next pkg-module slice)"),
    ("moby.zip", "ZipParser (the next pkg-module slice)"),
    ("test-documents-enc.rar", "RarParser"),
    (
        "test-documents-spanned.z01",
        "ZipParser (the next pkg-module slice)",
    ),
    (
        "test-documents-spanned.zip",
        "ZipParser (the next pkg-module slice)",
    ),
    ("test-documents.7z", "SevenZParser"),
    ("test-documents.rar", "RarParser"),
    (
        "test-documents.zip",
        "ZipParser (the next pkg-module slice)",
    ),
    (
        "test-zip-of-zip.zip",
        "ZipParser (the next pkg-module slice)",
    ),
    ("test7Z_protected_passTika.7z", "SevenZParser"),
    (
        "testComicBook.cb7",
        "SevenZParser and the comic book parsers",
    ),
    ("testComicBook.cbr", "RarParser and ComicBookDetector"),
    (
        "testComicBook.cbt",
        "the comic book parser (TarParserTest's comic book tests)",
    ),
    ("testEmbedded.zip", "ZipParser (the next pkg-module slice)"),
    (
        "testJAR_with_HTML.jar",
        "ZipParser (the next pkg-module slice)",
    ),
    (
        "testJAR_with_PEHDR.jar",
        "ZipParser (the next pkg-module slice)",
    ),
    (
        "testPACK200.pack",
        "pack200 is not ported (Commons Compress's Pack200 unpacker)",
    ),
    (
        "testZipEncrypted.zip",
        "ZipParser (the next pkg-module slice)",
    ),
    (
        "testZip_with_DataDescriptor.zip",
        "ZipParser (the next pkg-module slice)",
    ),
    (
        "testZip_with_DataDescriptor2.zip",
        "ZipParser (the next pkg-module slice)",
    ),
];

/// Documents whose container matches Java but whose embedded documents
/// wait on a parser: the first metadata object must match.
const PENDING_EMBEDDED: &[(&str, &str)] = &[
    (
        "test-documents.cpio",
        "the Office, PDF and RTF parsers; ZipParser for the ODT's thumbnails",
    ),
    (
        "test-documents.tar",
        "the Office, PDF and RTF parsers; ZipParser for the ODT's thumbnails",
    ),
    (
        "test-documents.tar.Z",
        "the Office, PDF, RTF and image parsers; ZipParser for the ODT's thumbnails",
    ),
    (
        "test-documents.tbz2",
        "the Office, PDF, RTF and image parsers; ZipParser for the ODT's thumbnails",
    ),
    (
        "test-documents.tgz",
        "the Office, PDF, RTF and image parsers; ZipParser for the ODT's thumbnails",
    ),
    (
        "testARofSND.ar",
        "the audio parser (tika-parser-audiovideo-module)",
    ),
];

type Golden = Vec<BTreeMap<String, serde_json::Value>>;

/// The metadata list, as the golden's JSON with the same keys dropped
/// and stack traces cut (`Corpus::rmeta`).
fn rust_rmeta(path: &std::path::Path) -> Golden {
    let encoding_detector = Arc::new(DefaultEncodingDetector::with_detectors(
        default_encoding_detectors(),
        &[],
    ));
    let default_parser = DefaultParser::with_encoding_detector(
        None,
        default_parsers(),
        Some(encoding_detector),
        &[],
    );
    let detector = Arc::new(DefaultDetector::with_detectors(
        None,
        default_detectors(),
        &[],
    ));
    let parser =
        AutoDetectParser::with_detector_and_parsers(detector, vec![Arc::new(default_parser)]);
    let mut context = ParseContext::new();
    let mut metadata = Metadata::new_instance(Some(&context));
    let factory = Arc::new(BasicContentHandlerFactory::new(HandlerType::Xml, -1));
    let mut handler = RecursiveParserWrapperHandler::new(factory);
    let mut tis = TikaInputStream::from_path_with(path, &mut metadata).unwrap();
    // a failure is recorded on the first metadata object
    let _ = RecursiveParserWrapper::new(Arc::new(parser)).parse(
        &mut tis,
        &mut handler,
        &mut metadata,
        &mut context,
    );
    let list = handler.get_metadata_list();
    let json = JsonMetadataList::new().to_json_string(Some(&list), false);
    let parsed: Golden = serde_json::from_str(&json).unwrap();
    parsed
        .into_iter()
        .map(|mut m| {
            m.retain(|k, _| {
                !tika_golden::VOLATILE_KEYS.contains(&k.as_str())
                    && !tika_golden::JAVA_ONLY_KEYS.contains(&k.as_str())
            });
            for (k, v) in m.iter_mut() {
                if k.starts_with(tika_golden::STACK_TRACE_KEY_PREFIX)
                    && let serde_json::Value::String(s) = v
                {
                    *s = tika_golden::stack_trace_header(s).to_string();
                }
            }
            m
        })
        .collect()
}

#[test]
fn rmeta_matches_java() {
    let corpus = tika_golden::corpus(CORPUS).expect("corpus");
    let mut checked = 0;
    let mut mismatches = Vec::new();
    for row in corpus.detect_rows() {
        let Some(expected) = corpus.rmeta(&row.path) else {
            continue;
        };
        let input = corpus.input(&row.path);
        if !input.exists() {
            eprintln!("skipping {}: no Java checkout", row.path);
            continue;
        }
        checked += 1;
        let mut actual = rust_rmeta(&input);
        let mut expected = expected;
        if let Some((_, why)) = PENDING_EMBEDDED.iter().find(|(p, _)| *p == row.path) {
            // an unported embedded parser may also hide that document's own
            // embedded documents: the count may differ
            assert!(
                actual.get(1..) != expected.get(1..),
                "{}'s embedded documents now match Java: drop it from PENDING_EMBEDDED ({why})",
                row.path
            );
            actual.truncate(1);
            expected.truncate(1);
        }
        if actual != expected {
            mismatches.push((row.path.clone(), brief_diff(&expected, &actual)));
        }
    }
    if checked == 0 {
        return;
    }
    let unexpected: Vec<&(String, String)> = mismatches
        .iter()
        .filter(|(p, _)| !PENDING.iter().any(|(q, _)| q == p))
        .collect();
    assert!(
        unexpected.is_empty(),
        "{} documents differ from Java:\n{}",
        unexpected.len(),
        unexpected
            .iter()
            .map(|(p, d)| format!("--- {p}\n{d}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    // a pending document that now matches leaves the list
    for (p, why) in PENDING {
        assert!(
            mismatches.iter().any(|(q, _)| q == p),
            "{p} now matches Java: drop it from PENDING ({why})"
        );
    }
}

/// The objects' count and, per object, the keys whose values differ.
fn brief_diff(expected: &Golden, actual: &Golden) -> String {
    let mut out = format!("objects java={} rust={}\n", expected.len(), actual.len());
    for (i, (e, a)) in expected.iter().zip(actual.iter()).enumerate() {
        let keys: std::collections::BTreeSet<&String> = e.keys().chain(a.keys()).collect();
        for k in keys {
            let (ev, av) = (e.get(k), a.get(k));
            if ev != av {
                let show = |v: Option<&serde_json::Value>| {
                    let s = v.map_or("-".to_string(), |v| v.to_string());
                    if s.len() > 300 {
                        format!("{}...", s.chars().take(300).collect::<String>())
                    } else {
                        s
                    }
                };
                out.push_str(&format!(
                    "  [{i}] {k}: java={} rust={}\n",
                    show(ev),
                    show(av)
                ));
            }
        }
    }
    out
}
