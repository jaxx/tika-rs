// SPDX-License-Identifier: Apache-2.0

//! Port of `ReadabilityJsoupFilterTest.java`.

mod common;

use std::panic::catch_unwind;
use std::sync::Arc;

use common::{assert_contains, assert_not_contained, jsoup_parser};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{
    Metadata, html, http_headers, readability_metadata as rm, tika_core_properties as tcp,
};
use tika_core::parser::{ParseContext, ParseRecord, Parser, RecursiveParserWrapper};
use tika_core::sax::{
    BasicContentHandlerFactory, ContentHandler, HandlerType, RecursiveParserWrapperHandler,
    ToHtmlContentHandler, ToXmlContentHandler,
};
use tika_parser_html::dom::Document;
use tika_parser_html::{CompositeJsoupFilter, JSoupParser, JsoupFilter, ReadabilityJsoupFilter};

const PARA: &str = "<p>The committee met on Tuesday, and after a long debate, it voted to adopt the proposal, which had been revised twice since the spring.</p>";

fn page() -> String {
    format!(
        "<html><head><title>Council vote passes after long debate | Example News</title>\
         <meta name=\"author\" content=\"A. Writer\"></head><body>\
         <nav class=\"menu\"><a href=\"/\">Home</a> <a href=\"/world\">World</a> <a href=\"/sport\">Sport</a></nav>\
         <div class=\"sidebar\"><a href=\"/x\">Most read nav link</a></div>\
         <article><h1>Council vote passes after long debate</h1>{}</article>\
         <footer class=\"footer\">Copyright footer text</footer></body></html>",
        PARA.repeat(8)
    )
}

fn html_metadata() -> Metadata {
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_TYPE, "text/html; charset=UTF-8");
    m
}

fn parse(html: &str, mut context: ParseContext) -> common::XmlResult {
    let mut tis = TikaInputStream::from_bytes(html.as_bytes().to_vec());
    let mut metadata = html_metadata();
    let mut handler = ToXmlContentHandler::new();
    jsoup_parser()
        .parse(&mut tis, &mut handler, &mut metadata, &mut context)
        .unwrap();
    common::XmlResult {
        xml: ContentHandler::as_string(&handler),
        metadata,
    }
}

fn with_filter(filter: ReadabilityJsoupFilter) -> ParseContext {
    let mut context = ParseContext::new();
    context.set::<Arc<dyn JsoupFilter>>(Some(Arc::new(filter)));
    context
}

#[derive(Debug)]
struct Append;

impl JsoupFilter for Append {
    fn filter(&self, mut document: Document, _: &mut Metadata, _: &ParseContext) -> Document {
        // document.body().appendElement("p").text("from-a")
        let body = document.body().unwrap();
        let p = document.create_element("p");
        let text = document.create_text("from-a");
        document.append_child(p, text);
        document.append_child(body, p);
        document
    }
}

#[derive(Debug)]
struct Suffix;

impl JsoupFilter for Suffix {
    fn filter(&self, mut document: Document, _: &mut Metadata, _: &ParseContext) -> Document {
        // document.select("p").last().appendText("-then-b")
        let last = document
            .all_elements()
            .into_iter()
            .rfind(|&e| document.element_name(e) == Some("p"))
            .unwrap();
        let text = document.create_text("-then-b");
        document.append_child(last, text);
        document
    }
}

// Java: ReadabilityJsoupFilterTest#testCompositeRunsInOrder
#[test]
fn test_composite_runs_in_order() {
    let mut context = ParseContext::new();
    let composite: Arc<dyn JsoupFilter> = Arc::new(CompositeJsoupFilter::new(vec![
        Arc::new(Append),
        Arc::new(Suffix),
    ]));
    context.set(Some(composite));
    assert_contains(
        "from-a-then-b",
        &parse("<html><body><p>x</p></body></html>", context).xml,
    );

    let mut context = ParseContext::new();
    let composite: Arc<dyn JsoupFilter> = Arc::new(CompositeJsoupFilter::new(vec![
        Arc::new(Suffix),
        Arc::new(Append),
    ]));
    context.set(Some(composite));
    let xml = parse("<html><body><p>x</p></body></html>", context).xml;
    assert_contains("x-then-b", &xml);
    assert_not_contained("from-a-then-b", &xml);
}

fn rmeta(html: &str, parser: JSoupParser, mut context: ParseContext) -> Vec<Metadata> {
    let mut tis = TikaInputStream::from_bytes(html.as_bytes().to_vec());
    let mut metadata = html_metadata();
    let wrapper = RecursiveParserWrapper::new(Arc::new(parser));
    let factory = Arc::new(BasicContentHandlerFactory::new(HandlerType::Xml, -1));
    let mut handler = RecursiveParserWrapperHandler::new(factory);
    // suppressException: true
    let _ = wrapper.parse(&mut tis, &mut handler, &mut metadata, &mut context);
    handler.get_metadata_list()
}

fn resource_types(list: &[Metadata]) -> Vec<Option<String>> {
    list[1..]
        .iter()
        .map(|m| m.get(&*tcp::EMBEDDED_RESOURCE_TYPE).map(str::to_string))
        .collect()
}

// Java: ReadabilityJsoupFilterTest#testInlineResourcesComeFromUnfilteredPage
#[test]
fn test_inline_resources_come_from_unfiltered_page() {
    // the sidebar Readability drops holds one of each inline resource
    let page = page().replace(
        "<div class=\"sidebar\">",
        "<div class=\"sidebar\">\
         <img src=\"data:text/plain;base64,aGVsbG8gZnJvbSBkYXRh\">\
         <iframe srcdoc=\"<p>framed page</p>\"></iframe>\
         <script src=\"side.js\">var sidebarWidget = 1;</script>",
    );
    let parser = || {
        let mut p = jsoup_parser();
        p.set_extract_scripts(true);
        p
    };

    let plain = rmeta(&page, parser(), ParseContext::new());
    let filtered = rmeta(&page, parser(), with_filter(ReadabilityJsoupFilter::new()));

    assert_eq!(Some(rm::STATUS_EXTRACTED), filtered[0].get(&*rm::STATUS));
    assert_not_contained(
        "Most read nav link",
        filtered[0].get(&*tcp::TIKA_CONTENT).unwrap(),
    );
    let some = |s: &str| Some(s.to_string());
    assert_eq!(
        vec![some("INLINE"), some("INLINE"), some("MACRO")],
        resource_types(&plain)
    );
    assert_eq!(resource_types(&plain), resource_types(&filtered));
    assert_eq!(Some("side.js"), filtered[3].get(&*html::SCRIPT_SOURCE));
    assert_contains(
        "sidebarWidget",
        filtered[3].get(&*tcp::TIKA_CONTENT).unwrap(),
    );
}

// Java: ReadabilityJsoupFilterTest#testOffByDefault
#[test]
fn test_off_by_default() {
    let r = parse(&page(), ParseContext::new());
    assert_contains("Most read nav link", &r.xml);
    assert_eq!(None, r.metadata.get(&*rm::STATUS));
}

// Java: ReadabilityJsoupFilterTest#testExtractsArticle
#[test]
fn test_extracts_article() {
    let r = parse(&page(), with_filter(ReadabilityJsoupFilter::new()));
    assert_eq!(Some(rm::STATUS_EXTRACTED), r.metadata.get(&*rm::STATUS));
    assert_contains("revised twice since the spring", &r.xml);
    assert_not_contained("Most read nav link", &r.xml);
    assert_not_contained("Copyright footer text", &r.xml);
    // head is untouched, so HTML metadata is as without the filter
    assert_eq!(
        Some("Council vote passes after long debate | Example News"),
        r.metadata.get(&*tcp::TITLE)
    );
    assert_eq!(Some("A. Writer"), r.metadata.get(&*rm::BYLINE));
    assert_eq!(
        Some("Council vote passes after long debate"),
        r.metadata.get(&*rm::TITLE)
    );
    assert_eq!(Some("true"), r.metadata.get(&*rm::READERABLE));
}

// Java: ReadabilityJsoupFilterTest#testNotReaderableEmitsWholeDocument
#[test]
fn test_not_readerable_emits_whole_document() {
    let nav = "<html><body><nav><a href=\"/\">Home</a></nav></body></html>";
    let r = parse(nav, with_filter(ReadabilityJsoupFilter::new()));
    assert_eq!(
        Some(rm::STATUS_NOT_READERABLE),
        r.metadata.get(&*rm::STATUS)
    );
    assert_eq!(Some("false"), r.metadata.get(&*rm::READERABLE));
    assert_contains("Home", &r.xml);

    // without the pre-check Readability returns a best attempt even here
    let mut ungated = ReadabilityJsoupFilter::new();
    ungated.set_require_readerable(false);
    let r = parse(nav, with_filter(ungated));
    assert_eq!(Some(rm::STATUS_EXTRACTED), r.metadata.get(&*rm::STATUS));
}

// Java: ReadabilityJsoupFilterTest#testNoArticleEmitsWholeDocument
#[test]
fn test_no_article_emits_whole_document() {
    let mut ungated = ReadabilityJsoupFilter::new();
    ungated.set_require_readerable(false);
    let r = parse(
        "<html><head><title>t</title></head><body></body></html>",
        with_filter(ungated),
    );
    assert_eq!(Some(rm::STATUS_NO_ARTICLE), r.metadata.get(&*rm::STATUS));
}

// Java: ReadabilityJsoupFilterTest#testLimitEmitsWholeDocument
#[test]
fn test_limit_emits_whole_document() {
    let mut filter = ReadabilityJsoupFilter::new();
    filter.set_max_elements(10);
    let r = parse(&page(), with_filter(filter));
    assert_eq!(Some(rm::STATUS_LIMIT), r.metadata.get(&*rm::STATUS));
    assert_contains("Most read nav link", &r.xml);

    let mut filter = ReadabilityJsoupFilter::new();
    filter.set_max_text_scanned(100);
    let r = parse(&page(), with_filter(filter));
    assert_eq!(Some(rm::STATUS_LIMIT), r.metadata.get(&*rm::STATUS));
}

// Java: ReadabilityJsoupFilterTest#testLimitsMustBePositive
#[test]
fn test_limits_must_be_positive() {
    // Java's IllegalArgumentException: a panic
    assert!(catch_unwind(|| ReadabilityJsoupFilter::new().set_max_elements(0)).is_err());
    assert!(catch_unwind(|| ReadabilityJsoupFilter::new().set_max_text_scanned(0)).is_err());
}

// Java: ReadabilityJsoupFilterTest#testEmbeddedHtmlDocumentIsFiltered
#[test]
fn test_embedded_html_document_is_filtered() {
    let mut context = with_filter(ReadabilityJsoupFilter::new());
    let record = ParseRecord::new_instance(Some(&context));
    record.enter_embedded();
    context.set(Some(record));
    let r = parse(&page(), context);
    assert_eq!(Some(rm::STATUS_EXTRACTED), r.metadata.get(&*rm::STATUS));
    assert_not_contained("Most read nav link", &r.xml);
}

// Java: ReadabilityJsoupFilterTest#testParseInlineIsNotFiltered
#[test]
fn test_parse_inline_is_not_filtered() {
    let mut handler = ToHtmlContentHandler::new();
    let mut m = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(page().into_bytes());
    JSoupParser::new()
        .parse_inline(
            &mut tis,
            &mut handler,
            &mut m,
            &mut with_filter(ReadabilityJsoupFilter::new()),
        )
        .unwrap();
    assert_contains("Most read nav link", &ContentHandler::as_string(&handler));
    assert_eq!(None, m.get(&*rm::STATUS));
}

// Java: ReadabilityJsoupFilterTest#testParseStringIsNotFiltered
#[test]
fn test_parse_string_is_not_filtered() {
    let mut handler = ToHtmlContentHandler::new();
    let mut m = Metadata::new();
    JSoupParser::new()
        .parse_string(
            &page(),
            &mut handler,
            &mut m,
            &mut with_filter(ReadabilityJsoupFilter::new()),
        )
        .unwrap();
    assert_contains("Most read nav link", &ContentHandler::as_string(&handler));
    assert_eq!(None, m.get(&*rm::STATUS));
}

// Java: ReadabilityJsoupFilterTest#testCommentDoesNotSplitParagraph
#[test]
fn test_comment_does_not_split_paragraph() {
    let html = format!(
        "<html><body><div>{}first half <!-- ad slot --> second half</div></body></html>",
        "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore, et dolore magna aliqua. ".repeat(4)
    );
    let mut ungated = ReadabilityJsoupFilter::new();
    ungated.set_require_readerable(false);
    let r = parse(&html, with_filter(ungated));
    assert_eq!(Some(rm::STATUS_EXTRACTED), r.metadata.get(&*rm::STATUS));
    assert_contains("first half  second half</p>", &r.xml);
}
