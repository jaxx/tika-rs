// SPDX-License-Identifier: Apache-2.0

//! Port of `EmbeddedDepthLimitTest`, plus `RecursiveParserWrapper`'s
//! paths, content, failures, write limit and context state.

use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::sync::Arc;

use tika_core::config::EmbeddedLimits;
use tika_core::error::TikaError;
use tika_core::extractor::EmbeddedMetadataLookup;
use tika_core::extractor::embedded_document_util::{
    get_embedded_document_extractor, get_stateless_parser,
};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::mime::{MediaType, MediaTypeRegistry, TEXT_PLAIN};
use tika_core::parser::{CompositeParser, ParseContext, Parser, RecursiveParserWrapper};
use tika_core::sax::{
    BasicContentHandlerFactory, ContentHandler, DefaultHandler, HandlerType,
    RecursiveParserWrapperHandler, XhtmlContentHandler,
};

fn nested() -> MediaType {
    MediaType::parse("application/x-nested").unwrap()
}

fn read_all(tis: &mut TikaInputStream) -> Result<String, TikaError> {
    let mut s = String::new();
    tis.read_to_string(&mut s)?;
    Ok(s)
}

/// Every document of this type contains one document of the same type,
/// five levels deep.
struct NestingParser;

impl Parser for NestingParser {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([nested()])
    }
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let level: i32 = read_all(tis)?.parse().unwrap();
        if level >= 5 {
            return Ok(());
        }
        let mut child = Metadata::new();
        child.set(&http_headers::CONTENT_TYPE, nested().to_string().as_str());
        let extractor = get_embedded_document_extractor(context);
        if extractor.should_parse_embedded(&child, context)? {
            let mut tis = TikaInputStream::from_bytes((level + 1).to_string().into_bytes());
            extractor.parse_embedded(&mut tis, handler, &mut child, context, false)?;
        }
        Ok(())
    }
}

// Java: EmbeddedDepthLimitTest#testMaxDepthCountsEmbeddingLevels
#[test]
fn test_max_depth_counts_embedding_levels() {
    for (max_depth, expected_documents, limit_reached) in [
        (-1, 6, false),
        (0, 1, true),
        (1, 2, true),
        (2, 3, true),
        (3, 4, true),
        (5, 6, false),
    ] {
        // two composite layers, as AutoDetectParser over DefaultParser
        let inner = CompositeParser::new(MediaTypeRegistry::new(), vec![Arc::new(NestingParser)]);
        let parser: Arc<dyn Parser> = Arc::new(CompositeParser::new(
            MediaTypeRegistry::new(),
            vec![Arc::new(inner)],
        ));
        let wrapper = RecursiveParserWrapper::new(parser);
        let mut handler = RecursiveParserWrapperHandler::new(Arc::new(
            BasicContentHandlerFactory::new(HandlerType::Ignore, -1),
        ));
        let mut context = ParseContext::new();
        let mut limits = EmbeddedLimits::default();
        limits.set_max_depth(max_depth);
        context.set(Some(limits));
        let mut metadata = Metadata::new();
        metadata.set(&http_headers::CONTENT_TYPE, nested().to_string().as_str());

        wrapper
            .parse(
                &mut TikaInputStream::from_bytes(b"0".to_vec()),
                &mut handler,
                &mut metadata,
                &mut context,
            )
            .unwrap();
        let documents = handler.get_metadata_list();
        assert_eq!(expected_documents, documents.len(), "{documents:?}");
        // the container is first; embedded documents follow in the order
        // they finish, so the deepest of them comes right after it
        let depths: HashSet<i32> = documents
            .iter()
            .map(|d| d.get_int(&tika_core_properties::EMBEDDED_DEPTH).unwrap())
            .collect();
        for depth in 0..expected_documents as i32 {
            assert!(
                depths.contains(&depth),
                "missing depth {depth} in {depths:?}"
            );
        }
        assert_eq!(
            limit_reached.then_some("true"),
            documents[0].get(&tika_core_properties::EMBEDDED_DEPTH_LIMIT_REACHED),
            "maxDepth {max_depth}"
        );
    }
}

// ---- paths, content, failures ----

/// Its input names what to do: `container` writes text and embeds `leaf`
/// (as `a.txt`), `fail` (as `dir/b.txt`) and `nest` (unnamed, holding
/// another `leaf`); `fail` writes text, then fails; `crash` fails the
/// container; `probe` embeds a `leaf`, then records what the context
/// offers.
struct ScriptParser;

fn embed(
    handler: &mut dyn ContentHandler,
    context: &mut ParseContext,
    body: &str,
    name: Option<&str>,
) -> Result<(), TikaError> {
    let mut child = Metadata::new();
    if let Some(name) = name {
        child.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
    }
    let mut tis = TikaInputStream::from_bytes(body.as_bytes().to_vec());
    get_embedded_document_extractor(context)
        .parse_embedded(&mut tis, handler, &mut child, context, true)
}

impl Parser for ScriptParser {
    fn get_supported_types(&self, _c: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([TEXT_PLAIN.clone()])
    }
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let script = read_all(tis)?;
        if script == "probe" {
            let stateless = get_stateless_parser(context).unwrap();
            metadata.set_str("stateless", stateless.class_name());
        }
        let snapshot = metadata.clone();
        let mut xhtml = XhtmlContentHandler::new(handler, &snapshot);
        xhtml.start_document()?;
        match script.as_str() {
            "container" => {
                xhtml.element("p", "outer")?;
                embed(&mut xhtml, context, "leaf", Some("a.txt"))?;
                embed(&mut xhtml, context, "fail", Some("dir/b.txt"))?;
                embed(&mut xhtml, context, "nest", None)?;
            }
            "nest" => embed(&mut xhtml, context, "leaf", None)?,
            "leaf" => xhtml.element("p", "leaf text")?,
            "fail" => {
                xhtml.element("p", "partial")?;
                return Err(TikaError::tika("boom"));
            }
            "crash" => {
                xhtml.element("p", "x")?;
                return Err(TikaError::tika("container boom"));
            }
            "probe" => embed(&mut xhtml, context, "leaf", Some("a.txt"))?,
            _ => {}
        }
        xhtml.end_document()?;
        drop(xhtml);
        if script == "probe" {
            let kept = context
                .get::<EmbeddedMetadataLookup>()
                .and_then(|l| l.kept(Some("/1")));
            let path = kept.and_then(|m| {
                m.get(&tika_core_properties::EMBEDDED_RESOURCE_PATH)
                    .map(str::to_string)
            });
            metadata.set_str("kept", path.as_deref());
        }
        Ok(())
    }
}

fn rmeta(
    wrapper: &RecursiveParserWrapper,
    factory: BasicContentHandlerFactory,
    script: &str,
) -> (Result<(), TikaError>, Vec<Metadata>) {
    let mut handler = RecursiveParserWrapperHandler::new(Arc::new(factory));
    let mut metadata = Metadata::new();
    let result = wrapper.parse(
        &mut TikaInputStream::from_bytes(script.as_bytes().to_vec()),
        &mut handler,
        &mut metadata,
        &mut ParseContext::new(),
    );
    (result, handler.get_metadata_list())
}

fn text() -> BasicContentHandlerFactory {
    BasicContentHandlerFactory::new(HandlerType::Text, -1)
}

fn get<'m>(m: &'m Metadata, p: &tika_core::metadata::Property) -> Option<&'m str> {
    m.get(p)
}

fn content(m: &Metadata) -> &str {
    get(m, &tika_core_properties::TIKA_CONTENT).unwrap_or("")
}

#[test]
fn test_paths_and_order() {
    let wrapper = RecursiveParserWrapper::new(Arc::new(ScriptParser));
    let (result, list) = rmeta(&wrapper, text(), "container");
    result.unwrap();
    assert_eq!(5, list.len(), "{list:?}");
    let field = |i: usize, p| get(&list[i], p).map(str::to_string);
    // container first, then in the order the documents finish
    assert_eq!(None, field(0, &tika_core_properties::EMBEDDED_ID_PATH));
    let ids: Vec<_> = (1..5)
        .map(|i| field(i, &tika_core_properties::EMBEDDED_ID_PATH).unwrap())
        .collect();
    assert_eq!(vec!["/1", "/2", "/3/4", "/3"], ids);
    let paths: Vec<_> = (1..5)
        .map(|i| field(i, &tika_core_properties::EMBEDDED_RESOURCE_PATH).unwrap())
        .collect();
    assert_eq!(
        vec!["/a.txt", "/b.txt", "/embedded-1/embedded-2", "/embedded-1"],
        paths
    );
    // as Java: the final names are generated again, in the order the
    // documents finished
    let finals: Vec<_> = (1..5)
        .map(|i| field(i, &tika_core_properties::FINAL_EMBEDDED_RESOURCE_PATH).unwrap())
        .collect();
    assert_eq!(
        vec!["/a.txt", "/b.txt", "/embedded-2/embedded-1", "/embedded-2"],
        finals
    );
    assert_eq!(
        Some("true".to_string()),
        field(3, &tika_core_properties::RESOURCE_NAME_EXTENSION_INFERRED)
    );
    assert_eq!(
        Some("4".to_string()),
        field(3, &tika_core_properties::EMBEDDED_ID)
    );
    let depths: Vec<_> = list
        .iter()
        .map(|m| m.get_int(&tika_core_properties::EMBEDDED_DEPTH).unwrap())
        .collect();
    assert_eq!(vec![0, 1, 1, 2, 1], depths);
    for m in &list {
        assert!(m.get(&tika_core_properties::PARSE_TIME_MILLIS).is_some());
    }
}

#[test]
fn test_content_per_document() {
    let wrapper = RecursiveParserWrapper::new(Arc::new(ScriptParser));
    let (_, list) = rmeta(&wrapper, text(), "container");
    let container = content(&list[0]);
    assert!(container.contains("outer"), "{container}");
    // the extractor's package-entry headings land in the container
    assert!(container.contains("a.txt"), "{container}");
    assert!(!container.contains("leaf text"), "{container}");
    assert!(content(&list[1]).contains("leaf text"));
    assert_eq!(
        Some("TEXT"),
        list[1].get(&tika_core_properties::TIKA_CONTENT_HANDLER_TYPE)
    );
    // "nest" writes nothing of its own: no content kept
    assert_eq!(None, list[4].get(&tika_core_properties::TIKA_CONTENT));
}

#[test]
fn test_ignore_keeps_no_content() {
    let wrapper = RecursiveParserWrapper::new(Arc::new(ScriptParser));
    let factory = BasicContentHandlerFactory::new(HandlerType::Ignore, -1);
    let (_, list) = rmeta(&wrapper, factory, "container");
    assert!(
        list.iter()
            .all(|m| m.get(&tika_core_properties::TIKA_CONTENT).is_none())
    );
}

#[test]
fn test_embedded_failure_is_recorded() {
    let wrapper = RecursiveParserWrapper::new(Arc::new(ScriptParser));
    let (result, list) = rmeta(&wrapper, text(), "container");
    result.unwrap();
    let failed = &list[2];
    let trace = failed
        .get(&tika_core_properties::EMBEDDED_EXCEPTION)
        .unwrap();
    assert!(trace.contains("boom"), "{trace}");
    assert!(content(failed).contains("partial"));
    assert_eq!(
        None,
        list[0].get(&tika_core_properties::CONTAINER_EXCEPTION)
    );
}

#[test]
fn test_uncaught_embedded_failure_reaches_the_extractor() {
    // the extractor itself records a Tika failure, so the container goes on
    let wrapper =
        RecursiveParserWrapper::with_catch_embedded_exceptions(Arc::new(ScriptParser), false);
    let (result, list) = rmeta(&wrapper, text(), "container");
    result.unwrap();
    assert_eq!(5, list.len());
    assert_eq!(None, list[2].get(&tika_core_properties::EMBEDDED_EXCEPTION));
}

#[test]
fn test_container_failure_is_recorded_and_returned() {
    let wrapper = RecursiveParserWrapper::new(Arc::new(ScriptParser));
    let (result, list) = rmeta(&wrapper, text(), "crash");
    let err = result.unwrap_err();
    assert!(err.to_string().contains("container boom"), "{err}");
    assert_eq!(1, list.len());
    let trace = list[0]
        .get(&tika_core_properties::CONTAINER_EXCEPTION)
        .unwrap();
    assert!(trace.contains("container boom"), "{trace}");
    assert!(content(&list[0]).contains('x'));
}

#[test]
fn test_write_limit_spans_the_tree() {
    let wrapper = RecursiveParserWrapper::new(Arc::new(ScriptParser));
    let factory = BasicContentHandlerFactory::new(HandlerType::Text, 12);
    let (result, list) = rmeta(&wrapper, factory, "container");
    // the limit is not a failure of the container
    result.unwrap();
    assert_eq!(
        Some("true"),
        list[0].get(&tika_core_properties::WRITE_LIMIT_REACHED)
    );
    assert_eq!(
        None,
        list[0].get(&tika_core_properties::CONTAINER_EXCEPTION)
    );
    let written: usize = list.iter().map(|m| content(m).trim().chars().count()).sum();
    assert!(written <= 12, "{list:?}");
}

#[test]
fn test_write_limit_without_throwing() {
    let wrapper = RecursiveParserWrapper::new(Arc::new(ScriptParser));
    let factory = BasicContentHandlerFactory::with_options(HandlerType::Text, 3, false);
    let (result, list) = rmeta(&wrapper, factory, "container");
    result.unwrap();
    assert_eq!(
        None,
        list[0].get(&tika_core_properties::WRITE_LIMIT_REACHED)
    );
    // the markup's newlines count too: nothing but them gets through
    let written: usize = list.iter().map(|m| content(m).chars().count()).sum();
    assert!(written <= 3, "{list:?}");
    assert!(list.iter().all(|m| !content(m).contains("out")), "{list:?}");
}

#[test]
fn test_context_during_the_parse() {
    let wrapper = RecursiveParserWrapper::new(Arc::new(ScriptParser));
    let (result, list) = rmeta(&wrapper, text(), "probe");
    result.unwrap();
    // the context's parser is stateful: the stateless one is what it wraps
    assert_eq!(Some(ScriptParser.class_name()), list[0].get("stateless"));
    // a finished embedded document is kept by its id path
    assert_eq!(Some("/a.txt"), list[0].get("kept"));
}

#[test]
#[should_panic(expected = "ContentHandler must implement RecursiveParserWrapperHandler")]
fn test_requires_a_recursive_handler() {
    let wrapper = RecursiveParserWrapper::new(Arc::new(ScriptParser));
    let _ = wrapper.parse(
        &mut TikaInputStream::from_bytes(b"leaf".to_vec()),
        &mut DefaultHandler,
        &mut Metadata::new(),
        &mut ParseContext::new(),
    );
}

#[test]
fn test_get_resource_name() {
    let counter = std::sync::atomic::AtomicI32::new(0);
    let name = |m: &mut Metadata| RecursiveParserWrapper::get_resource_name(m, &counter);
    let mut m = Metadata::new();
    m.set(&tika_core_properties::INTERNAL_PATH, "a/b/c.doc");
    assert_eq!("c.doc", name(&mut m));
    let mut m = Metadata::new();
    m.set(&tika_core_properties::EMBEDDED_RELATIONSHIP_ID, "rId7");
    assert_eq!("rId7", name(&mut m));
    let mut m = Metadata::new();
    m.set_int(&tika_core_properties::VERSION_NUMBER, 3);
    assert_eq!("version-number-3", name(&mut m));
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_TYPE, "text/plain");
    assert_eq!("embedded-1.txt", name(&mut m));
    assert_eq!(
        Some("true"),
        m.get(&tika_core_properties::RESOURCE_NAME_EXTENSION_INFERRED)
    );
    let mut m = Metadata::new();
    m.set(&tika_core_properties::RESOURCE_NAME_KEY, "x\\y.pdf");
    assert_eq!("y.pdf", name(&mut m));
}
