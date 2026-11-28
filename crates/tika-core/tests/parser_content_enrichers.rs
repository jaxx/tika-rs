// SPDX-License-Identifier: Apache-2.0

//! `ContentEnrichersTest`: dispatch to content enrichers, by list and by
//! discovery in the context's parser.

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers, tiff, tika_core_properties};
use tika_core::mime::MediaType;
use tika_core::parser::enricher::{
    CompositeContentEnricher, ContentEnricher, GatedEnricher, RecordedSizeCheck, TextRecognizer,
    TextRecognizerSelection, content_enrichers,
};
use tika_core::parser::inference::Engine;
use tika_core::parser::{CompositeParser, ParseContext, Parser, ParserDecorator};
use tika_core::sax::{ContentHandler, DefaultHandler};

fn png() -> MediaType {
    MediaType::image("png").unwrap()
}

fn tiff_type() -> MediaType {
    MediaType::image("tiff").unwrap()
}

fn ocr_png() -> MediaType {
    MediaType::image("ocr-png").unwrap()
}

fn types(t: &[MediaType]) -> BTreeSet<MediaType> {
    t.iter().cloned().collect()
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    /// Java's `RecordingParser`: a plain parser
    Plain,
    /// `RecognizingParser`: a text recognizer that does or does not
    /// recognize for the parse
    Recognizing(bool),
    /// `AnnotatingParser`: an enricher, not a recognizer
    Annotating,
}

/// `RecordingParser` and its subclasses: counts its calls and notes the
/// parser override it sees.
struct RecordingParser {
    types: BTreeSet<MediaType>,
    kind: Kind,
    calls: AtomicUsize,
    override_seen_during_parse: Mutex<Option<String>>,
}

impl RecordingParser {
    fn new(types: &[MediaType], kind: Kind) -> Arc<Self> {
        Arc::new(RecordingParser {
            types: self::types(types),
            kind,
            calls: AtomicUsize::new(0),
            override_seen_during_parse: Mutex::new(None),
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

fn recording(t: &[MediaType]) -> Arc<RecordingParser> {
    RecordingParser::new(t, Kind::Plain)
}

fn recognizing(t: &[MediaType], recognizes: bool) -> Arc<RecordingParser> {
    RecordingParser::new(t, Kind::Recognizing(recognizes))
}

fn annotating(t: &[MediaType]) -> Arc<RecordingParser> {
    RecordingParser::new(t, Kind::Annotating)
}

impl Engine for RecordingParser {}
impl ContentEnricher for RecordingParser {}
impl TextRecognizer for RecordingParser {
    fn recognizes_text(&self, _context: &ParseContext) -> bool {
        matches!(self.kind, Kind::Recognizing(true))
    }
}

impl Parser for RecordingParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        self.types.clone()
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.override_seen_during_parse.lock().unwrap() = metadata
            .get(&*tika_core_properties::CONTENT_TYPE_PARSER_OVERRIDE)
            .map(str::to_string);
        Ok(())
    }

    fn class_name(&self) -> &'static str {
        match self.kind {
            Kind::Plain => "ContentEnrichersTest$RecordingParser",
            Kind::Recognizing(_) => "ContentEnrichersTest$RecognizingParser",
            Kind::Annotating => "ContentEnrichersTest$AnnotatingParser",
        }
    }

    fn as_content_enricher(&self) -> Option<&dyn ContentEnricher> {
        match self.kind {
            Kind::Plain => None,
            _ => Some(self),
        }
    }

    fn as_text_recognizer(&self) -> Option<&dyn TextRecognizer> {
        match self.kind {
            Kind::Recognizing(_) => Some(self),
            _ => None,
        }
    }
}

type ParseFn = dyn Fn(&mut Metadata, &mut ParseContext) -> Result<(), TikaError> + Send + Sync;

/// Java's anonymous `Parser`s: supports image/png, runs a closure.
struct FnParser {
    f: Box<ParseFn>,
}

fn fn_parser(
    f: impl Fn(&mut Metadata, &mut ParseContext) -> Result<(), TikaError> + Send + Sync + 'static,
) -> Arc<dyn Parser> {
    Arc::new(FnParser { f: Box::new(f) })
}

impl Parser for FnParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        types(&[png()])
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        (self.f)(metadata, context)
    }
}

/// `spiDefaults(found...)`: a `DefaultParser` whose
/// `getAllComponentParsers()` is the given list, in order.
struct SpiDefaults {
    parsers: Vec<Arc<dyn Parser>>,
}

fn spi_defaults(parsers: Vec<Arc<dyn Parser>>) -> Arc<dyn Parser> {
    Arc::new(SpiDefaults { parsers })
}

impl Parser for SpiDefaults {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.parsers
            .iter()
            .flat_map(|p| p.get_supported_types(context))
            .collect()
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        unreachable!("never dispatched to")
    }

    fn component_parsers(&self) -> Option<Vec<Arc<dyn Parser>>> {
        Some(self.parsers.clone())
    }

    fn is_default_parser(&self) -> bool {
        true
    }
}

fn dynp<P: Parser + 'static>(p: &Arc<P>) -> Arc<dyn Parser> {
    Arc::clone(p) as Arc<dyn Parser>
}

fn list_of(enrichers: &[Arc<dyn Parser>]) -> CompositeContentEnricher {
    CompositeContentEnricher::new(enrichers.to_vec())
}

fn target(media_type: Option<&MediaType>) -> Metadata {
    let mut target = Metadata::new();
    if let Some(t) = media_type {
        target.set(&http_headers::CONTENT_TYPE, t.to_string().as_str());
    }
    target
}

fn composite_of(parsers: &[Arc<dyn Parser>]) -> Arc<dyn Parser> {
    Arc::new(CompositeParser::with_default_registry(parsers.to_vec()))
}

fn set_parser(context: &mut ParseContext, parser: Arc<dyn Parser>) {
    context.set::<Arc<dyn Parser>>(Some(parser));
}

fn get(
    enrichers: Option<&CompositeContentEnricher>,
    t: &MediaType,
    context: &ParseContext,
) -> Option<Arc<dyn Parser>> {
    content_enrichers::get(enrichers, Some(t), &target(Some(t)), context)
}

fn has(
    enrichers: Option<&CompositeContentEnricher>,
    t: &MediaType,
    context: &ParseContext,
) -> bool {
    content_enrichers::has_text_recognizer(enrichers, Some(t), &target(Some(t)), context)
}

fn invoke(
    enricher: &Arc<dyn Parser>,
    metadata: &mut Metadata,
    context: &mut ParseContext,
) -> Result<(), TikaError> {
    enricher.parse(
        &mut TikaInputStream::from_bytes(Vec::new()),
        &mut DefaultHandler,
        metadata,
        context,
    )
}

// Java: ContentEnrichersTest#testTinyImagesGetNoEnricher
#[test]
fn test_tiny_images_get_no_enricher() {
    let mut context = ParseContext::new();
    let engine = recording(&[png()]);
    let list = list_of(&[dynp(&engine)]);
    let mut spacer = target(Some(&png()));
    spacer.set_int(&tiff::IMAGE_WIDTH, 600);
    spacer.set_int(&tiff::IMAGE_LENGTH, 1);
    assert!(content_enrichers::get(Some(&list), Some(&png()), &spacer, &context).is_none());
    let mut picture = target(Some(&png()));
    picture.set_int(&tiff::IMAGE_WIDTH, 2);
    picture.set_int(&tiff::IMAGE_LENGTH, 2);
    assert!(content_enrichers::get(Some(&list), Some(&png()), &picture, &context).is_some());
    let dispatched = get(Some(&list), &png(), &context).expect("unknown size passes");
    // the image parser records the size between dispatch and the call
    invoke(&dispatched, &mut spacer, &mut context).unwrap();
    assert_eq!(0, engine.calls(), "gated again once the size is known");
    // the probe for a render has no size and is never gated
    assert!(
        content_enrichers::has_text_recognizer(
            Some(&list_of(&[dynp(&recognizing(&[png()], true))])),
            Some(&png()),
            &spacer,
            &context
        ),
        "the gate is dispatch, not capability"
    );
    // an entry's own threshold, above the floor
    let gated: Arc<dyn Parser> = Arc::new(GatedEnricher::new(
        dynp(&engine),
        vec![Arc::new(RecordedSizeCheck::new(100, 50))],
    ));
    let mut icon = target(Some(&png()));
    icon.set_int(&tiff::IMAGE_WIDTH, 64);
    icon.set_int(&tiff::IMAGE_LENGTH, 64);
    invoke(&gated, &mut icon, &mut context).unwrap();
    assert_eq!(0, engine.calls(), "narrower than 100");
    invoke(&gated, &mut target(Some(&png())), &mut context).unwrap();
    assert_eq!(1, engine.calls(), "unknown size passes");
    let gated_recognizer: Arc<dyn Parser> = Arc::new(GatedEnricher::new(
        dynp(&recognizing(&[png()], true)),
        vec![Arc::new(RecordedSizeCheck::new(1, 1))],
    ));
    assert!(
        content_enrichers::as_text_recognizer(&gated_recognizer).is_some(),
        "the recognizer is seen through the decorator"
    );
}

// Java: ContentEnrichersTest#testHasTextRecognizer
#[test]
fn test_has_text_recognizer() {
    let mut context = ParseContext::new();
    let annotator = dynp(&recording(&[png()]));
    assert!(
        !has(
            Some(&list_of(std::slice::from_ref(&annotator))),
            &png(),
            &context
        ),
        "an enricher that does not declare the capability is not a recognizer"
    );
    assert!(has(
        Some(&list_of(&[
            annotator.clone(),
            dynp(&recognizing(&[png()], true))
        ])),
        &png(),
        &context
    ));
    assert!(
        !has(
            Some(&list_of(&[dynp(&recognizing(&[png()], false))])),
            &png(),
            &context
        ),
        "a recognizer that declines for this parse does not count"
    );
    assert!(!has(
        Some(&list_of(&[dynp(&recognizing(&[png()], true))])),
        &tiff_type(),
        &context
    ));
    assert!(!has(None, &png(), &context));
    assert!(!content_enrichers::has_text_recognizer(
        None,
        None,
        &target(None),
        &context
    ));
    // no list: found by interface
    set_parser(
        &mut context,
        composite_of(&[dynp(&recognizing(&[png()], true))]),
    );
    assert!(has(None, &png(), &context));
    assert!(!has(None, &tiff_type(), &context));
    set_parser(
        &mut context,
        composite_of(&[dynp(&recognizing(&[png()], false))]),
    );
    assert!(
        !has(None, &png(), &context),
        "a discovered recognizer that declines for this parse does not count"
    );
    set_parser(&mut context, composite_of(&[dynp(&annotating(&[png()]))]));
    assert!(
        !has(None, &png(), &context),
        "a discovered annotator is not a recognizer"
    );
    // a legacy image/ocr-* claimant counts as a recognizer
    set_parser(
        &mut context,
        composite_of(&[dynp(&recording(&[ocr_png()]))]),
    );
    assert!(has(None, &png(), &context));
    // a list is authoritative
    assert!(!has(Some(&list_of(&[annotator])), &png(), &context));
}

// Java: ContentEnrichersTest#testSuspendedRecognizers
#[test]
fn test_suspended_recognizers() {
    let mut context = ParseContext::new();
    let annotator = recording(&[png()]);
    let recognizer = recognizing(&[png()], true);
    let declining = recognizing(&[png()], false);
    let legacy = recording(&[ocr_png()]);
    let list = list_of(&[
        dynp(&recognizer),
        dynp(&annotator),
        dynp(&declining),
        dynp(&legacy),
    ]);
    let only_recognizer = list_of(&[dynp(&recognizer)]);
    let annotators;
    {
        let _scope = content_enrichers::suspend_recognizers(&mut context);
        annotators = get(Some(&list), &png(), &context);
        assert!(annotators.is_some());
        assert!(!has(Some(&list), &png(), &context));
        assert!(get(Some(&only_recognizer), &png(), &context).is_none());
    }
    invoke(&annotators.unwrap(), &mut Metadata::new(), &mut context).unwrap();
    assert_eq!(1, annotator.calls());
    assert_eq!(0, recognizer.calls());
    assert_eq!(
        0,
        declining.calls(),
        "a recognizer that declines is not an annotator"
    );
    assert_eq!(0, legacy.calls(), "a legacy claimant is a recognizer");
    assert!(get(Some(&only_recognizer), &png(), &context).is_some());
    assert!(has(Some(&list), &png(), &context));
    // no list: the discovered engine is filtered the same way
    set_parser(&mut context, composite_of(&[dynp(&annotating(&[png()]))]));
    {
        let scope = content_enrichers::suspend_recognizers(&mut context);
        assert!(get(None, &png(), &context).is_some());
        scope.close();
    }
    set_parser(
        &mut context,
        composite_of(&[dynp(&recognizing(&[png()], true))]),
    );
    {
        let _scope = content_enrichers::suspend_recognizers(&mut context);
        assert!(get(None, &png(), &context).is_none());
    }
    assert!(get(None, &png(), &context).is_some());
}

// Java: ContentEnrichersTest#testDisabledPerRequest
#[test]
fn test_disabled_per_request() {
    let list = list_of(&[
        dynp(&recognizing(&[png()], true)),
        dynp(&recording(&[png()])),
    ]);
    let mut off = ParseContext::new();
    let mut selection = TextRecognizerSelection::new();
    selection.set_enabled(false);
    off.set(Some(selection));
    assert!(content_enrichers::is_disabled(&off));
    assert!(get(Some(&list), &png(), &off).is_none());
    assert!(!has(Some(&list), &png(), &off));
    set_parser(
        &mut off,
        composite_of(&[dynp(&recognizing(&[png()], true))]),
    );
    assert!(get(None, &png(), &off).is_none(), "discovery is off too");
    let on = ParseContext::new();
    assert!(!content_enrichers::is_disabled(&on));
    assert!(get(Some(&list), &png(), &on).is_some());
    assert!(has(Some(&list), &png(), &on));
}

// Java: ContentEnrichersTest#testSuspendedDispatch
#[test]
fn test_suspended_dispatch() {
    let mut context = ParseContext::new();
    let list = list_of(&[
        dynp(&recognizing(&[png()], true)),
        dynp(&recording(&[png()])),
    ]);
    {
        let _outer = content_enrichers::suspend(&mut context);
        assert!(get(Some(&list), &png(), &context).is_none());
        assert!(!has(Some(&list), &png(), &context));
        {
            let _inner = content_enrichers::suspend(&mut context);
            assert!(get(Some(&list), &png(), &context).is_none());
        }
        assert!(
            get(Some(&list), &png(), &context).is_none(),
            "an inner scope restores the outer suspension, it does not lift it"
        );
        {
            let _inner = content_enrichers::suspend_recognizers(&mut context);
            assert!(get(Some(&list), &png(), &context).is_none());
        }
        assert!(
            get(Some(&list), &png(), &context).is_none(),
            "a recognizer scope inside a full suspension changes nothing on close"
        );
    }
    assert!(get(Some(&list), &png(), &context).is_some());
    assert!(has(Some(&list), &png(), &context));
}

// Java: ContentEnrichersTest#testHasTextRecognizerRefusedDuringEnrichment
#[test]
fn test_has_text_recognizer_refused_during_enrichment() {
    let mut context = ParseContext::new();
    let reentrant = fn_parser(|metadata, ctx| {
        let nested = has(ctx.get::<CompositeContentEnricher>(), &png(), ctx);
        metadata.set_str("nested-recognizer", if nested { "yes" } else { "no" });
        Ok(())
    });
    let enrichers = list_of(&[reentrant, dynp(&recognizing(&[png()], true))]);
    context.set(Some(enrichers.clone()));
    assert!(has(Some(&enrichers), &png(), &context));
    let mut metadata = Metadata::new();
    let enricher = get(Some(&enrichers), &png(), &context).unwrap();
    invoke(&enricher, &mut metadata, &mut context).unwrap();
    assert_eq!(Some("no"), metadata.get("nested-recognizer"));
}

// Java: ContentEnrichersTest#testExplicitListWinsOverDiscovered
#[test]
fn test_explicit_list_wins_over_discovered() {
    let explicit = recording(&[png()]);
    let discovered = recognizing(&[png()], true);
    let enrichers = list_of(&[dynp(&explicit)]);
    let mut context = ParseContext::new();
    set_parser(&mut context, composite_of(&[dynp(&discovered)]));
    let enricher = get(Some(&enrichers), &png(), &context).unwrap();
    invoke(&enricher, &mut Metadata::new(), &mut context).unwrap();
    assert_eq!(1, explicit.calls());
    assert_eq!(0, discovered.calls());
    assert_eq!(None, *explicit.override_seen_during_parse.lock().unwrap());
}

// Java: ContentEnrichersTest#testDiscoveredRecognizerInvokedDirectly
#[test]
fn test_discovered_recognizer_invoked_directly() {
    let engine = recognizing(&[png()], true);
    let mut context = ParseContext::new();
    set_parser(
        &mut context,
        composite_of(&[dynp(&recording(&[png()])), dynp(&engine)]),
    );
    let enricher = get(None, &png(), &context).unwrap();
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, png().to_string().as_str());
    invoke(&enricher, &mut metadata, &mut context).unwrap();
    assert_eq!(1, engine.calls());
    assert_eq!(None, *engine.override_seen_during_parse.lock().unwrap());
    assert_eq!(
        None,
        metadata.get(&*tika_core_properties::CONTENT_TYPE_PARSER_OVERRIDE)
    );
    assert_eq!(
        Some(png().to_string().as_str()),
        metadata.get(&http_headers::CONTENT_TYPE)
    );
    assert_eq!(
        Some(engine.class_name()),
        metadata.get(&*tika_core_properties::TIKA_PARSED_BY)
    );
    // a plain parser is dispatch, not enrichment
    set_parser(&mut context, composite_of(&[dynp(&recording(&[png()]))]));
    assert!(get(None, &png(), &context).is_none());
}

// Java: ContentEnrichersTest#testDiscoveryPrecedence
#[test]
fn test_discovery_precedence() {
    let spi_first = recognizing(&[png()], true);
    let spi_last = recognizing(&[png()], true);
    let defaults = spi_defaults(vec![dynp(&spi_first), dynp(&spi_last)]);
    let mut context = ParseContext::new();
    set_parser(&mut context, composite_of(std::slice::from_ref(&defaults)));
    let enricher = get(None, &png(), &context).unwrap();
    invoke(&enricher, &mut Metadata::new(), &mut context).unwrap();
    assert_eq!(1, spi_last.calls(), "within a tier the last claimant wins");
    assert_eq!(0, spi_first.calls());
    let configured = recognizing(&[png()], true);
    set_parser(
        &mut context,
        composite_of(&[dynp(&configured), defaults.clone()]),
    );
    let enricher = get(None, &png(), &context).unwrap();
    invoke(&enricher, &mut Metadata::new(), &mut context).unwrap();
    assert_eq!(
        1,
        configured.calls(),
        "an engine configured under parsers wins"
    );
    assert_eq!(1, spi_last.calls());
    let excluded = ParserDecorator::without_types(dynp(&configured), types(&[png()]));
    set_parser(&mut context, composite_of(&[excluded, defaults]));
    let enricher = get(None, &png(), &context).unwrap();
    invoke(&enricher, &mut Metadata::new(), &mut context).unwrap();
    assert_eq!(
        1,
        configured.calls(),
        "an excluded type falls through to the next tier"
    );
    assert_eq!(2, spi_last.calls());
}

// Java: ContentEnrichersTest#testDefaultParserFilterAppliesToDiscovery
#[test]
fn test_default_parser_filter_applies_to_discovery() {
    let defaults = spi_defaults(vec![dynp(&recognizing(&[png(), tiff_type()], true))]);
    let mut context = ParseContext::new();
    set_parser(
        &mut context,
        composite_of(&[ParserDecorator::with_mime_filters(
            defaults.clone(),
            None,
            Some(types(&[png()])),
        )]),
    );
    assert!(
        get(None, &png(), &context).is_none(),
        "excluded on default-parser"
    );
    assert!(get(None, &tiff_type(), &context).is_some());
    set_parser(
        &mut context,
        composite_of(&[ParserDecorator::with_mime_filters(
            defaults,
            Some(types(&[tiff_type()])),
            None,
        )]),
    );
    assert!(
        get(None, &png(), &context).is_none(),
        "not included on default-parser"
    );
    assert!(get(None, &tiff_type(), &context).is_some());
}

// Java: ContentEnrichersTest#testTextRecognizerSeenThroughDecorator
#[test]
fn test_text_recognizer_seen_through_decorator() {
    let decorated = ParserDecorator::with_mime_filters(
        dynp(&recognizing(&[png(), tiff_type()], true)),
        None,
        Some(types(&[tiff_type()])),
    );
    let mut context = ParseContext::new();
    let list = list_of(std::slice::from_ref(&decorated));
    assert!(has(Some(&list), &png(), &context));
    assert!(!has(Some(&list), &tiff_type(), &context));
    set_parser(&mut context, composite_of(&[decorated]));
    assert!(has(None, &png(), &context));
    assert!(!has(None, &tiff_type(), &context));
}

// Java: ContentEnrichersTest#testLegacyClaimantHonorsRealTypeFilter
#[test]
fn test_legacy_claimant_honors_real_type_filter() {
    let legacy = dynp(&recording(&[
        ocr_png(),
        MediaType::image("ocr-tiff").unwrap(),
    ]));
    let mut context = ParseContext::new();
    set_parser(
        &mut context,
        composite_of(&[ParserDecorator::with_mime_filters(
            legacy.clone(),
            None,
            Some(types(&[tiff_type()])),
        )]),
    );
    assert!(get(None, &tiff_type(), &context).is_none());
    assert!(get(None, &png(), &context).is_some());
    set_parser(
        &mut context,
        composite_of(&[ParserDecorator::with_mime_filters(
            legacy,
            Some(types(&[tiff_type()])),
            None,
        )]),
    );
    assert!(get(None, &tiff_type(), &context).is_some());
    assert!(get(None, &png(), &context).is_none());
}

// Java: ContentEnrichersTest#testExcludeAppliesToLegacyPseudoType
#[test]
fn test_exclude_applies_to_legacy_pseudo_type() {
    // either spelling of the excluded type must work
    let legacy = [ocr_png(), MediaType::image("ocr-tiff").unwrap()];
    for spelling in ["image/tiff", "image/ocr-tiff"] {
        let excluded = ParserDecorator::without_types(
            dynp(&recording(&legacy)),
            types(&[MediaType::parse(spelling).unwrap()]),
        );
        let enrichers = list_of(&[excluded]);
        assert_eq!(
            types(&[png()]),
            enrichers.get_supported_types(),
            "{spelling}"
        );
        assert!(
            enrichers.get_enrichers(&tiff_type()).is_empty(),
            "{spelling}"
        );
    }
}

// Java: ContentEnrichersTest#testLegacyClaimantDiscovered
#[test]
fn test_legacy_claimant_discovered() {
    let legacy = recording(&[ocr_png()]);
    let mut context = ParseContext::new();
    set_parser(&mut context, composite_of(&[dynp(&legacy)]));
    let enricher = get(None, &png(), &context).unwrap();
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, png().to_string().as_str());
    invoke(&enricher, &mut metadata, &mut context).unwrap();
    assert_eq!(1, legacy.calls());
    assert_eq!(
        None,
        *legacy.override_seen_during_parse.lock().unwrap(),
        "nothing is minted any more"
    );
    assert_eq!(
        Some(png().to_string().as_str()),
        metadata.get(&http_headers::CONTENT_TYPE)
    );
    assert!(get(None, &tiff_type(), &context).is_none());
}

// Java: ContentEnrichersTest#testNoneAvailable
#[test]
fn test_none_available() {
    let mut context = ParseContext::new();
    assert!(get(None, &png(), &context).is_none());
    // composite that claims nothing
    set_parser(&mut context, composite_of(&[dynp(&recognizing(&[], true))]));
    assert!(get(None, &png(), &context).is_none());
    assert!(content_enrichers::get(None, None, &target(None), &context).is_none());
}

// Java: ContentEnrichersTest#testConfiguredListIsAuthoritative
#[test]
fn test_configured_list_is_authoritative() {
    let enrichers = list_of(&[dynp(&recording(&[png()]))]);
    let mut context = ParseContext::new();
    set_parser(
        &mut context,
        composite_of(&[dynp(&recognizing(&[tiff_type()], true))]),
    );
    assert!(get(Some(&enrichers), &tiff_type(), &context).is_none());
    assert!(get(None, &tiff_type(), &context).is_some());
}

// Java: ContentEnrichersTest#testParametersIgnoredInMatching
#[test]
fn test_parameters_ignored_in_matching() {
    let explicit = recording(&[png()]);
    let enrichers = list_of(&[dynp(&explicit)]);
    let mut context = ParseContext::new();
    let with_params = MediaType::parse("image/png; charset=binary").unwrap();
    let enricher = get(Some(&enrichers), &with_params, &context)
        .expect("parameterized type must match the base-type registration");
    invoke(&enricher, &mut Metadata::new(), &mut context).unwrap();
    assert_eq!(1, explicit.calls());
}

// Java: ContentEnrichersTest#testEnricherCannotRewriteContentType
#[test]
fn test_enricher_cannot_rewrite_content_type() {
    let rewriting = fn_parser(|metadata, _| {
        metadata.set(&http_headers::CONTENT_TYPE, "application/pdf");
        Ok(())
    });
    let enrichers = list_of(&[rewriting]);
    let mut context = ParseContext::new();
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, png().to_string().as_str());
    let enricher = get(Some(&enrichers), &png(), &context).unwrap();
    invoke(&enricher, &mut metadata, &mut context).unwrap();
    assert_eq!(
        Some(png().to_string().as_str()),
        metadata.get(&http_headers::CONTENT_TYPE)
    );
    let mut unset = Metadata::new();
    let enricher = get(Some(&enrichers), &png(), &context).unwrap();
    invoke(&enricher, &mut unset, &mut context).unwrap();
    assert_eq!(None, unset.get(&http_headers::CONTENT_TYPE));
}

type Order = Arc<Mutex<Vec<String>>>;

fn named_enricher(name: &'static str, order: &Order, fail: bool) -> Arc<dyn Parser> {
    let order = Arc::clone(order);
    fn_parser(move |_, _| {
        order.lock().unwrap().push(name.to_string());
        if fail {
            return Err(TikaError::tika(format!("{name} failed")));
        }
        Ok(())
    })
}

fn order_of(order: &Order) -> Vec<String> {
    order.lock().unwrap().clone()
}

// Java: ContentEnrichersTest#testRuntimeFailureAbortsChainWithEarlierFailureSuppressed
#[test]
fn test_runtime_failure_aborts_chain_with_earlier_failure_suppressed() {
    let order: Order = Arc::default();
    let failing = named_enricher("failing", &order, true);
    let blowing_order = Arc::clone(&order);
    let blowing_up = fn_parser(move |_, _| {
        blowing_order.lock().unwrap().push("blowingUp".to_string());
        panic!("boom");
    });
    let third = named_enricher("third", &order, false);
    let enrichers = list_of(&[failing, blowing_up, third]);
    let mut context = ParseContext::new();
    let enricher = get(Some(&enrichers), &png(), &context).unwrap();
    let thrown = catch_unwind(AssertUnwindSafe(|| {
        invoke(&enricher, &mut Metadata::new(), &mut context)
    }));
    let panic = thrown.expect_err("the panic propagates");
    assert_eq!(Some(&"boom"), panic.downcast_ref::<&str>());
    assert_eq!(vec!["failing", "blowingUp"], order_of(&order));
    // Java attaches "failing failed" to the NPE as suppressed; a panic
    // cannot carry it, so it is logged
}

// Java: ContentEnrichersTest#testAllMatchingEnrichersRunInOrder
#[test]
fn test_all_matching_enrichers_run_in_order() {
    let order: Order = Arc::default();
    let first = named_enricher("first", &order, false);
    let second = named_enricher("second", &order, false);
    let enrichers = list_of(&[first.clone(), second]);
    let mut context = ParseContext::new();
    let enricher = get(Some(&enrichers), &png(), &context).unwrap();
    let mut metadata = Metadata::new();
    invoke(&enricher, &mut metadata, &mut context).unwrap();
    assert_eq!(vec!["first", "second"], order_of(&order));
    // both members share one class: recorded once
    assert_eq!(
        vec![first.class_name().to_string()],
        metadata.get_values(&*tika_core_properties::TIKA_PARSED_BY),
        "an invoked enricher is recorded as the composite would record it"
    );
}

// Java: ContentEnrichersTest#testChainIsBestEffortAndStillReportsFailure
#[test]
fn test_chain_is_best_effort_and_still_reports_failure() {
    let order: Order = Arc::default();
    let failing = named_enricher("failing", &order, true);
    let second = named_enricher("second", &order, false);
    let enrichers = list_of(&[failing, second]);
    let mut context = ParseContext::new();
    let enricher = get(Some(&enrichers), &png(), &context).unwrap();
    let thrown = invoke(&enricher, &mut Metadata::new(), &mut context).unwrap_err();
    assert!(thrown.is_tika_exception());
    // the failure did not stop the second enricher, and was still returned
    assert_eq!(vec!["failing", "second"], order_of(&order));
    assert_eq!("failing failed", thrown.to_string());
    // the guard is released even when the chain fails
    assert!(get(Some(&enrichers), &png(), &context).is_some());
}

// Java: ContentEnrichersTest#testTimeoutAbortsChainImmediately
#[test]
fn test_timeout_aborts_chain_immediately() {
    let order: Order = Arc::default();
    let timing_order = Arc::clone(&order);
    let timing_out = fn_parser(move |_, _| {
        timing_order.lock().unwrap().push("timingOut".to_string());
        Err(TikaError::timeout_with("budget spent", 1, 1))
    });
    let second = named_enricher("second", &order, false);
    let enrichers = list_of(&[timing_out, second]);
    let mut context = ParseContext::new();
    let enricher = get(Some(&enrichers), &png(), &context).unwrap();
    let thrown = invoke(&enricher, &mut Metadata::new(), &mut context).unwrap_err();
    assert!(matches!(thrown, TikaError::Timeout { .. }));
    assert_eq!(vec!["timingOut"], order_of(&order));
}

/// A legacy engine advertising `image/ocr-png`, `image/jp2` and
/// `image/ocr-jp2`.
struct LegacyEngine {
    order: Order,
}

impl Parser for LegacyEngine {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        types(&[
            ocr_png(),
            MediaType::image("jp2").unwrap(),
            MediaType::image("ocr-jp2").unwrap(),
        ])
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        _handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.order.lock().unwrap().push("legacyEngine".to_string());
        Ok(())
    }
}

// Java: ContentEnrichersTest#testLegacyOcrTypeAdvertisementsMatchRealTypes
#[test]
fn test_legacy_ocr_type_advertisements_match_real_types() {
    let order: Order = Arc::default();
    let legacy_engine: Arc<dyn Parser> = Arc::new(LegacyEngine {
        order: Arc::clone(&order),
    });
    let enrichers = list_of(&[legacy_engine]);
    let mut context = ParseContext::new();
    let for_png = get(Some(&enrichers), &png(), &context)
        .expect("ocr-png advertisement must be nameable for image/png");
    invoke(&for_png, &mut Metadata::new(), &mut context).unwrap();
    assert_eq!(vec!["legacyEngine"], order_of(&order));
    order.lock().unwrap().clear();
    let jp2 = MediaType::image("jp2").unwrap();
    let for_jp2 = get(Some(&enrichers), &jp2, &context).unwrap();
    invoke(&for_jp2, &mut Metadata::new(), &mut context).unwrap();
    assert_eq!(
        vec!["legacyEngine"],
        order_of(&order),
        "real + pseudo advertisement of the same type must run once"
    );
}

// Java: ContentEnrichersTest#testRecursionGuard
#[test]
fn test_recursion_guard() {
    let mut context = ParseContext::new();
    // an enricher that tries to re-enter enrichment from inside its own parse
    let reentrant = fn_parser(|metadata, ctx| {
        let nested = get(ctx.get::<CompositeContentEnricher>(), &png(), ctx);
        metadata.set_str(
            "nested-enricher",
            if nested.is_none() {
                "refused"
            } else {
                "allowed"
            },
        );
        Ok(())
    });
    let enrichers = list_of(&[reentrant]);
    context.set(Some(enrichers.clone()));
    let enricher = get(Some(&enrichers), &png(), &context).unwrap();
    let mut metadata = Metadata::new();
    invoke(&enricher, &mut metadata, &mut context).unwrap();
    assert_eq!(Some("refused"), metadata.get("nested-enricher"));
    // and enrichment is available again once the first one completes
    assert!(get(Some(&enrichers), &png(), &context).is_some());
}

fn same(a: &[Arc<dyn Parser>], b: &[&Arc<dyn Parser>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| Arc::ptr_eq(x, y))
}

// Java: ContentEnrichersTest#testResolveOneEnginePerType
#[test]
fn test_resolve_one_engine_per_type() {
    let spi_first = recognizing(&[png(), tiff_type()], true);
    let spi_last = recognizing(&[tiff_type()], true);
    let configured = dynp(&recognizing(&[png()], true));
    let (first, last) = (dynp(&spi_first), dynp(&spi_last));
    let resolved = content_enrichers::resolve(&composite_of(&[
        configured.clone(),
        spi_defaults(vec![first.clone(), last.clone()]),
    ]));
    assert_eq!(types(&[png(), tiff_type()]), resolved.get_supported_types());
    assert!(
        same(resolved.get_enrichers(&png()), &[&configured]),
        "an engine configured under parsers wins its types"
    );
    assert!(
        same(resolved.get_enrichers(&tiff_type()), &[&last]),
        "within the default tier the last claimant wins"
    );
    assert!(!resolved.is_legacy_claimant(&configured));
    let mut context = ParseContext::new();
    assert!(has(Some(&resolved), &png(), &context));
    let enricher = get(Some(&resolved), &tiff_type(), &context).unwrap();
    invoke(&enricher, &mut Metadata::new(), &mut context).unwrap();
    assert_eq!(1, spi_last.calls());
    assert_eq!(0, spi_first.calls());
    // a filter on the default-parser entry applies to the engines inside it
    let resolved =
        content_enrichers::resolve(&composite_of(&[ParserDecorator::with_mime_filters(
            spi_defaults(vec![first.clone(), last]),
            None,
            Some(types(&[tiff_type()])),
        )]));
    assert_eq!(types(&[png()]), resolved.get_supported_types());
    assert!(same(resolved.get_enrichers(&png()), &[&first]));
    assert!(
        content_enrichers::resolve(&composite_of(&[dynp(&recording(&[png()]))])).is_empty(),
        "a tree without enrichers resolves to nothing"
    );
}

// Java: ContentEnrichersTest#testLegacyClaimantIsRecognizerOnBothPaths
#[test]
fn test_legacy_claimant_is_recognizer_on_both_paths() {
    let legacy = dynp(&recording(&[ocr_png()]));
    let context = ParseContext::new();
    assert!(
        has(
            Some(&list_of(std::slice::from_ref(&legacy))),
            &png(),
            &context
        ),
        "named in the list"
    );
    let resolved = content_enrichers::resolve(&composite_of(&[spi_defaults(vec![legacy.clone()])]));
    assert!(same(resolved.get_enrichers(&png()), &[&legacy]));
    assert!(resolved.is_legacy_claimant(&legacy));
    assert!(has(Some(&resolved), &png(), &context), "resolved");
    assert!(
        !has(
            Some(&list_of(&[dynp(&annotating(&[png()]))])),
            &png(),
            &context
        ),
        "an enricher advertising real types without the capability is not one"
    );
}

#[test]
fn legacy_ocr_types() {
    assert!(content_enrichers::is_legacy_ocr_type(&ocr_png()));
    assert!(!content_enrichers::is_legacy_ocr_type(&png()));
    assert_eq!(
        png(),
        content_enrichers::strip_legacy_ocr_prefix(&ocr_png())
    );
    assert_eq!(png(), content_enrichers::strip_legacy_ocr_prefix(&png()));
    let annotator = dynp(&annotating(&[png()]));
    assert!(content_enrichers::is_enricher(&annotator));
    assert!(content_enrichers::as_enricher(&annotator).is_some());
    assert!(content_enrichers::as_text_recognizer(&annotator).is_none());
    assert!(!content_enrichers::is_enricher(&dynp(&recording(&[png()]))));
}
