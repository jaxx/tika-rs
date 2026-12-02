// SPDX-License-Identifier: Apache-2.0

//! Not Java tests (Java tests these classes only through the encoding
//! detector modules): `CompositeEncodingDetector`, `DefaultEncodingDetector`,
//! `OverrideEncodingDetector`, `EncodingResult`, `EncodingDetectorContext`,
//! `AutoDetectReader`'s fallbacks and `AbstractEncodingDetectorParser`.

use std::io;
use std::sync::Arc;

use tika_core::detect::{
    AutoDetectReader, CompositeEncodingDetector, DefaultEncodingDetector, EncodingDetector,
    EncodingDetectorContext, EncodingResult, FnEncodingDetector, OverrideEncodingDetector,
    OverrideEncodingDetectorConfig, ResultType,
};
use tika_core::io::TikaInputStream;
use tika_core::java::io::Reader;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties as tcp};
use tika_core::parser::{
    AbstractEncodingDetectorParser, AutoDetectParser, CompositeParser, DefaultParser, ParseContext,
    Parser, ParserDecorator, inject_encoding_detector,
};

fn cs(name: &str) -> Charset {
    Charset::for_name(name).unwrap()
}

/// A detector named `name` that always answers `results`.
#[derive(Debug)]
struct Fixed {
    name: &'static str,
    results: Vec<EncodingResult>,
    meta: bool,
}

impl EncodingDetector for Fixed {
    fn detect(
        &self,
        _: Option<&mut TikaInputStream>,
        _: &mut Metadata,
        context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        if self.meta {
            // a meta detector sees the base results in the context
            let shared = EncodingDetectorContext::from_parse_context(context).expect("a context");
            let mut ctx = shared.lock().unwrap();
            ctx.set_arbitration_info(Some("scored".to_string()));
            assert!(!ctx.get_results().is_empty() || self.results.is_empty());
        }
        Ok(self.results.clone())
    }

    fn class_name(&self) -> &'static str {
        self.name
    }

    fn is_meta(&self) -> bool {
        self.meta
    }
}

fn fixed(name: &'static str, results: Vec<EncodingResult>) -> Arc<dyn EncodingDetector> {
    Arc::new(Fixed {
        name,
        results,
        meta: false,
    })
}

fn meta(name: &'static str, results: Vec<EncodingResult>) -> Arc<dyn EncodingDetector> {
    Arc::new(Fixed {
        name,
        results,
        meta: true,
    })
}

fn run(detector: &dyn EncodingDetector, metadata: &mut Metadata) -> Vec<EncodingResult> {
    let mut context = ParseContext::new();
    let r = detector.detect(None, metadata, &mut context).unwrap();
    // the detector context never outlives the detection
    assert!(EncodingDetectorContext::from_parse_context(&context).is_none());
    r
}

#[test]
fn first_match_wins() {
    let d = CompositeEncodingDetector::new(vec![
        fixed("a.Empty", vec![]),
        fixed("a.First", vec![EncodingResult::new(cs("UTF-8"), 0.5)]),
        fixed("a.Second", vec![EncodingResult::new(cs("Big5"), 0.9)]),
    ]);
    let mut m = Metadata::new();
    let r = run(&d, &mut m);
    assert_eq!(cs("UTF-8"), r[0].get_charset());
    assert_eq!(Some("UTF-8"), m.get(&tcp::DETECTED_ENCODING));
    assert_eq!(Some("First"), m.get(&tcp::ENCODING_DETECTOR));
    assert_eq!(None, m.get(&tcp::ENCODING_DETECTION_TRACE));
    // nobody answers: nothing set
    let mut m = Metadata::new();
    assert!(
        run(
            &CompositeEncodingDetector::new(vec![fixed("a.Empty", vec![])]),
            &mut m
        )
        .is_empty()
    );
    assert_eq!(None, m.get(&tcp::DETECTED_ENCODING));
}

#[test]
fn a_nested_composite_does_not_name_itself() {
    let inner = Arc::new(CompositeEncodingDetector::new(vec![fixed(
        "a.Inner",
        vec![EncodingResult::new(cs("UTF-8"), 0.5)],
    )]));
    let d = CompositeEncodingDetector::new(vec![inner]);
    let mut m = Metadata::new();
    run(&d, &mut m);
    // the inner one named its detector; the outer one leaves that be
    assert_eq!(Some("Inner"), m.get(&tcp::ENCODING_DETECTOR));
}

#[test]
fn a_meta_detector_arbitrates_and_credits_the_proposer() {
    let d = CompositeEncodingDetector::new(vec![
        meta("a.Judge", vec![EncodingResult::new(cs("Big5"), 0.7)]),
        fixed(
            "a.Declared",
            vec![EncodingResult::with_type(
                cs("UTF-8"),
                1.0,
                None,
                ResultType::Declarative,
            )],
        ),
        fixed(
            "a.Stats",
            vec![
                EncodingResult::new(cs("Big5"), 0.6),
                EncodingResult::new(cs("GBK"), 0.3),
            ],
        ),
    ]);
    let mut m = Metadata::new();
    let r = run(&d, &mut m);
    assert_eq!(cs("Big5"), r[0].get_charset());
    assert_eq!(Some("Big5"), m.get(&tcp::DETECTED_ENCODING));
    assert_eq!(Some("Stats"), m.get(&tcp::ENCODING_DETECTOR));
    assert_eq!(
        Some("Declared->UTF-8[DECLARATIVE], Stats->Big5[STATISTICAL](0.60) [scored]"),
        m.get(&tcp::ENCODING_DETECTION_TRACE)
    );
}

#[test]
fn a_meta_detector_that_abstains_leaves_the_first_base_result() {
    let d = CompositeEncodingDetector::new(vec![
        fixed("a.First", vec![EncodingResult::new(cs("UTF-8"), 0.5)]),
        meta("a.Judge", vec![]),
    ]);
    let mut m = Metadata::new();
    assert_eq!(cs("UTF-8"), run(&d, &mut m)[0].get_charset());
    assert_eq!(Some("First"), m.get(&tcp::ENCODING_DETECTOR));
    // a winner no base detector proposed is credited to the meta detector
    let d = CompositeEncodingDetector::new(vec![
        fixed("a.First", vec![EncodingResult::new(cs("UTF-8"), 0.5)]),
        meta("a.Judge", vec![EncodingResult::new(cs("GBK"), 0.5)]),
    ]);
    let mut m = Metadata::new();
    run(&d, &mut m);
    assert_eq!(Some("Judge"), m.get(&tcp::ENCODING_DETECTOR));
    // nothing at all
    let d = CompositeEncodingDetector::new(vec![fixed("a.None", vec![]), meta("a.Judge", vec![])]);
    assert!(run(&d, &mut Metadata::new()).is_empty());
}

#[test]
fn exclusions_and_a_second_meta_detector() {
    let d = CompositeEncodingDetector::with_exclusions(
        vec![
            fixed("a.Gone", vec![EncodingResult::new(cs("GBK"), 1.0)]),
            fixed("a.Kept", vec![EncodingResult::new(cs("UTF-8"), 1.0)]),
            meta("a.Judge", vec![]),
            meta("a.Ignored", vec![EncodingResult::new(cs("Big5"), 1.0)]),
        ],
        &["a.Gone"],
    );
    assert_eq!(3, d.get_detectors().len());
    let mut m = Metadata::new();
    // a.Ignored is not used: a.Judge abstains, a.Kept's answer stands
    assert_eq!(cs("UTF-8"), run(&d, &mut m)[0].get_charset());
}

#[test]
fn default_encoding_detector() {
    let d = DefaultEncodingDetector::new();
    let names: Vec<&str> = d.get_detectors().iter().map(|d| d.class_name()).collect();
    assert_eq!(
        vec![
            "org.apache.tika.detect.BOMDetector",
            "org.apache.tika.detect.MetadataCharsetDetector"
        ],
        names
    );
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_TYPE, "text/plain; charset=UTF-16LE");
    let mut tis = TikaInputStream::from_bytes(b"\xEF\xBB\xBFabc".to_vec());
    let r = d
        .detect(Some(&mut tis), &mut m, &mut ParseContext::new())
        .unwrap();
    // the BOM comes first
    assert_eq!(cs("UTF-8"), r[0].get_charset());
    assert_eq!(Some("BOMDetector"), m.get(&tcp::ENCODING_DETECTOR));
    // each class once
    let twice = DefaultEncodingDetector::with_detectors(
        vec![
            fixed("a.A", vec![]),
            fixed("a.A", vec![]),
            fixed("a.B", vec![]),
        ],
        &[],
    );
    assert_eq!(2, twice.get_detectors().len());
}

#[test]
fn override_encoding_detector() {
    let r = run(&OverrideEncodingDetector::new(), &mut Metadata::new());
    assert_eq!(cs("UTF-8"), r[0].get_charset());
    assert_eq!(ResultType::Declarative, r[0].get_result_type());
    let d = OverrideEncodingDetector::with_config(&OverrideEncodingDetectorConfig {
        charset: "ISO-8859-2".to_string(),
    })
    .unwrap();
    assert_eq!(cs("ISO-8859-2"), d.get_charset());
    assert!(
        OverrideEncodingDetector::with_config(&OverrideEncodingDetectorConfig {
            charset: "nope".to_string()
        })
        .is_err()
    );
}

#[test]
fn encoding_result() {
    let r = EncodingResult::with_label(cs("IBM420"), 1.5, Some("IBM420-ltr"));
    assert_eq!(1.0, r.get_confidence());
    assert_eq!("IBM420-ltr(IBM420)@1.00[STATISTICAL]", r.to_string());
    let r = EncodingResult::new(cs("UTF-8"), 0.9);
    assert_eq!("UTF-8", r.get_label());
    assert_eq!("UTF-8@0.90[STATISTICAL]", r.to_string());
    assert_eq!(0.0, EncodingResult::new(cs("UTF-8"), -1.0).get_confidence());
    assert_eq!(
        "x-windows-949",
        EncodingResult::new(cs("EUC-KR"), 1.0)
            .get_decode_as()
            .name()
    );
}

#[test]
fn encoding_detector_context() {
    let mut c = EncodingDetectorContext::new();
    c.add_result(vec![], "Empty");
    c.add_result(
        vec![
            EncodingResult::new(cs("windows-1252"), 0.4),
            EncodingResult::new(cs("Shift_JIS"), 0.2),
        ],
        "Mojibuster",
    );
    c.add_result(vec![EncodingResult::new(cs("Shift_JIS"), 0.7)], "Other");
    assert_eq!(2, c.get_results().len());
    assert_eq!(
        vec![cs("windows-1252"), cs("Shift_JIS")],
        c.get_unique_charsets()
    );
    assert_eq!(0.7, c.get_top_confidence_for(cs("Shift_JIS")));
    assert_eq!(0.0, c.get_top_confidence_for(cs("UTF-8")));
    assert_eq!(
        "Mojibuster=windows-1252@0.40[STATISTICAL]",
        c.get_results()[0].to_string()
    );
}

fn read(
    bytes: &[u8],
    metadata: &mut Metadata,
    detector: &dyn EncodingDetector,
) -> (String, Charset) {
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    let mut reader = AutoDetectReader::new(&mut tis, metadata, detector).unwrap();
    (reader.read_to_string().unwrap(), reader.get_charset())
}

#[test]
fn auto_detect_reader_falls_back_to_metadata_then_latin1() {
    let none = FnEncodingDetector(
        |_: Option<&mut TikaInputStream>, _: &mut Metadata, _: &mut ParseContext| Ok(vec![]),
    );
    // the Content-Type charset, without WHATWG normalisation
    let mut m = Metadata::new();
    m.set(
        &http_headers::CONTENT_TYPE,
        "text/plain; charset=ISO-8859-2",
    );
    let (text, charset) = read(b"\xB1", &mut m, &none);
    assert_eq!(("ą".to_string(), cs("ISO-8859-2")), (text, charset));
    assert_eq!(Some("ISO-8859-2"), m.get(&tcp::DETECTED_ENCODING));
    assert_eq!(
        Some("AutoDetectReader-charset-metadata-fallback"),
        m.get(&tcp::ENCODING_DETECTOR)
    );
    // then Content-Encoding (normalised: US-ASCII is windows-1252)
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_ENCODING, "US-ASCII");
    assert_eq!(cs("windows-1252"), read(b"x", &mut m, &none).1);
    // then ISO-8859-1
    let mut m = Metadata::new();
    let (text, charset) = read(b"caf\xE9\x92", &mut m, &none);
    assert_eq!(
        ("café\u{92}".to_string(), cs("ISO-8859-1")),
        (text, charset)
    );
    assert_eq!(
        Some("AutoDetectReader-default-fallback"),
        m.get(&tcp::ENCODING_DETECTOR)
    );
}

#[test]
fn auto_detect_reader_with_the_default_detector() {
    let mut m = Metadata::new();
    let bytes = b"\xFF\xFEa\x00b\x00".to_vec();
    let mut tis = TikaInputStream::from_bytes(bytes);
    let mut reader = AutoDetectReader::with_default_detector(&mut tis, &mut m).unwrap();
    assert_eq!(cs("UTF-16LE"), reader.get_charset());
    // UTF-16LE keeps its BOM; the reader drops the U+FEFF
    assert_eq!("ab", reader.read_to_string().unwrap());
    // a decoded superset is recorded
    let mut m = Metadata::new();
    m.set(
        &http_headers::CONTENT_TYPE,
        "text/plain; charset=ISO-8859-9",
    );
    let mut tis = TikaInputStream::from_bytes(b"\x80".to_vec());
    let mut reader = AutoDetectReader::with_default_detector(&mut tis, &mut m).unwrap();
    assert_eq!(cs("windows-1254"), reader.get_charset());
    assert_eq!("€", reader.read_to_string().unwrap());
    assert_eq!(Some("windows-1254"), m.get(&tcp::DECODED_CHARSET));
}

#[test]
fn a_charset_with_no_decoder_is_an_error() {
    let ebcdic_dbcs = FnEncodingDetector(
        |_: Option<&mut TikaInputStream>, _: &mut Metadata, _: &mut ParseContext| {
            Ok(vec![EncodingResult::new(cs("x-IBM930"), 1.0)])
        },
    );
    let mut tis = TikaInputStream::from_bytes(b"x".to_vec());
    let e = AutoDetectReader::new(&mut tis, &mut Metadata::new(), &ebcdic_dbcs).unwrap_err();
    assert_eq!(
        "java.io.UnsupportedEncodingException: x-IBM930",
        e.java_to_string()
    );
}

#[test]
fn abstract_encoding_detector_parser() {
    let p = AbstractEncodingDetectorParser::new();
    // built lazily, then kept
    let d = p.get_encoding_detector();
    assert!(Arc::ptr_eq(&d, &p.get_encoding_detector()));
    assert_eq!(
        "org.apache.tika.detect.DefaultEncodingDetector",
        d.class_name()
    );
    // the context's wins
    let mut context = ParseContext::new();
    let own: Arc<dyn EncodingDetector> = Arc::new(OverrideEncodingDetector::new());
    context.set::<Arc<dyn EncodingDetector>>(Some(Arc::clone(&own)));
    assert!(Arc::ptr_eq(&own, &p.get_encoding_detector_for(&context)));
    let set: Arc<dyn EncodingDetector> = Arc::new(OverrideEncodingDetector::new());
    p.set_encoding_detector(Arc::clone(&set));
    assert!(Arc::ptr_eq(
        &set,
        &p.get_encoding_detector_for(&ParseContext::new())
    ));
    let q = AbstractEncodingDetectorParser::with_encoding_detector(Arc::clone(&set));
    assert!(Arc::ptr_eq(&set, &q.get_encoding_detector()));
}

/// A parser holding an encoding-detector slot (Java: a subclass of
/// `AbstractEncodingDetectorParser`).
#[derive(Debug, Default)]
struct TextLike(AbstractEncodingDetectorParser);

impl Parser for TextLike {
    fn get_supported_types(
        &self,
        _context: &ParseContext,
    ) -> std::collections::BTreeSet<tika_core::mime::MediaType> {
        std::collections::BTreeSet::new()
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        _handler: &mut dyn tika_core::sax::ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), tika_core::error::TikaError> {
        Ok(())
    }

    fn as_encoding_detector_parser(&self) -> Option<&AbstractEncodingDetectorParser> {
        Some(&self.0)
    }
}

/// `DefaultParser.getDefaultParsers` / `ParserLoader.injectDependenciesRecursively`:
/// the configured detector reaches every encoding-detector parser, through
/// composites and decorators.
#[test]
fn the_configured_encoding_detector_is_injected() {
    let configured: Arc<dyn EncodingDetector> = Arc::new(OverrideEncodingDetector::new());
    let (plain, decorated, nested) = (
        Arc::new(TextLike::default()),
        Arc::new(TextLike::default()),
        Arc::new(TextLike::default()),
    );
    let parsers: Vec<Arc<dyn Parser>> = vec![
        plain.clone(),
        Arc::new(ParserDecorator::new(decorated.clone())),
        Arc::new(CompositeParser::with_default_registry(vec![nested.clone()])),
    ];
    let default_parser =
        DefaultParser::with_encoding_detector(None, parsers, Some(Arc::clone(&configured)), &[]);
    for p in [&plain, &decorated, &nested] {
        assert!(Arc::ptr_eq(&configured, &p.0.get_encoding_detector()));
    }
    // without one, each keeps its lazy default
    let own = Arc::new(TextLike::default());
    let _ = DefaultParser::with_parsers(None, vec![own.clone()], &[]);
    assert_eq!(
        "org.apache.tika.detect.DefaultEncodingDetector",
        own.0.get_encoding_detector().class_name()
    );
    // the loader's walk over the whole tree
    let other: Arc<dyn EncodingDetector> = Arc::new(OverrideEncodingDetector::new());
    let auto = AutoDetectParser::with_parsers(vec![Arc::new(default_parser)]);
    inject_encoding_detector(&auto, &other);
    for p in [&plain, &decorated, &nested] {
        assert!(Arc::ptr_eq(&other, &p.0.get_encoding_detector()));
    }
}
