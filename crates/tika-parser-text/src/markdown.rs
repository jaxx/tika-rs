// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.markdown.MarkdownParser`.

use std::collections::BTreeSet;
use std::sync::Arc;

use pulldown_cmark::{
    Alignment, CodeBlockKind, Event, HeadingLevel, LinkType, Options, Tag, TagEnd,
};
use tika_core::detect::{AutoDetectReader, EncodingDetector};
use tika_core::error::TikaError;
use tika_core::extractor::embedded_document_util::{
    get_embedded_document_extractor, record_embedded_stream_exception,
};
use tika_core::io::TikaInputStream;
use tika_core::java::io::Reader;
use tika_core::metadata::{
    Metadata, http_headers,
    tika_core_properties::{self as tcp, EmbeddedResourceType},
};
use tika_core::mime::MediaType;
use tika_core::parser::{AbstractEncodingDetectorParser, ParseContext, Parser};
use tika_core::sax::{Attributes, ContentHandler, XhtmlContentHandler};
use tika_parser_datauri_commons::{DataURIScheme, DataURISchemeUtil};

/// commonmark-java's `maxOpenBlockParsers(64)`: the document's own block
/// counts as one.
const MAX_OPEN_BLOCKS: usize = 64;

fn markdown() -> MediaType {
    MediaType::new("text", "markdown")
}

/// `MarkdownParser`: Markdown (`text/markdown`), CommonMark with the GFM
/// tables and strikethrough extensions, as structured XHTML. Raw HTML is
/// kept as escaped text; `data:` URIs in link and image destinations and in
/// raw HTML become embedded documents.
#[derive(Debug, Clone, Default)]
pub struct MarkdownParser {
    encoding_detector: AbstractEncodingDetectorParser,
}

impl MarkdownParser {
    /// `new MarkdownParser()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `new MarkdownParser(encodingDetector)`.
    pub fn with_encoding_detector(encoding_detector: Arc<dyn EncodingDetector>) -> Self {
        MarkdownParser {
            encoding_detector: AbstractEncodingDetectorParser::with_encoding_detector(
                encoding_detector,
            ),
        }
    }
}

impl Parser for MarkdownParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [markdown()].into_iter().collect()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let text = {
            let detector = self.encoding_detector.get_encoding_detector_for(context);
            let mut reader = AutoDetectReader::new(tis, metadata, detector.as_ref())?;
            let charset = reader.get_charset();
            metadata.set(
                &http_headers::CONTENT_TYPE,
                markdown().with_param("charset", charset.name()).as_str(),
            );
            metadata.set(&http_headers::CONTENT_ENCODING, charset.name());
            reader.read_to_string()?
        };
        let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
        let events: Vec<Event<'_>> = pulldown_cmark::Parser::new_ext(&text, options).collect();
        let mut stream_exceptions = Vec::new();
        let result = {
            let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
            xhtml.start_document()?;
            let mut visitor = Visitor {
                xhtml: &mut xhtml,
                context,
                data_uri: DataURISchemeUtil::new(),
                stream_exceptions: &mut stream_exceptions,
                blocks: Vec::new(),
                suppressed: 0,
                table: None,
            };
            visitor.visit(&events).and_then(|()| xhtml.end_document())
        };
        // Java records these as they happen; the head was written already
        for e in &stream_exceptions {
            record_embedded_stream_exception(e, metadata, Some(context));
        }
        result
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.markdown.MarkdownParser"
    }

    fn as_encoding_detector_parser(&self) -> Option<&AbstractEncodingDetectorParser> {
        Some(&self.encoding_detector)
    }
}

/// The table being written: its alignments, the next cell's column, and
/// whether `<tbody>` is open.
struct Table {
    alignments: Vec<Alignment>,
    column: usize,
    in_head: bool,
    body_open: bool,
}

/// `XhtmlMarkdownVisitor`: the Markdown events as XHTML SAX events.
struct Visitor<'v, 'x, 'a, 'm> {
    xhtml: &'v mut XhtmlContentHandler<'a, 'm>,
    context: &'x mut ParseContext,
    data_uri: DataURISchemeUtil,
    stream_exceptions: &'v mut Vec<TikaError>,
    /// the open block elements (`None` for one not written: past the
    /// nesting limit)
    blocks: Vec<Option<&'static str>>,
    /// how many open blocks are past the limit
    suppressed: usize,
    table: Option<Table>,
}

fn attrs(pairs: &[(&str, &str)]) -> Attributes {
    let mut atts = Attributes::new();
    for (name, value) in pairs {
        atts.add_attribute("", name, name, "CDATA", value);
    }
    atts
}

fn heading_tag(level: HeadingLevel) -> &'static str {
    match level {
        HeadingLevel::H1 => "h1",
        HeadingLevel::H2 => "h2",
        HeadingLevel::H3 => "h3",
        HeadingLevel::H4 => "h4",
        HeadingLevel::H5 => "h5",
        HeadingLevel::H6 => "h6",
    }
}

/// `language(info)`: the info string's first word.
fn language(info: &str) -> Option<&str> {
    let trimmed = java_trim(info);
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.split(' ').next().unwrap_or(trimmed))
}

/// `String.trim()`: strips chars up to U+0020.
fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

fn alignment(a: Alignment) -> Option<&'static str> {
    match a {
        Alignment::Left => Some("left"),
        Alignment::Center => Some("center"),
        Alignment::Right => Some("right"),
        Alignment::None => None,
    }
}

impl Visitor<'_, '_, '_, '_> {
    fn start(&mut self, name: &str, atts: &Attributes) -> Result<(), TikaError> {
        self.xhtml.start_element_attrs(name, atts)
    }

    fn end(&mut self, name: &str) -> Result<(), TikaError> {
        self.xhtml.end_element_named(name)
    }

    fn characters(&mut self, text: &str) -> Result<(), TikaError> {
        self.xhtml.characters_str(text)
    }

    /// A block element: written unless the nesting limit is reached
    /// (commonmark-java stops opening blocks there).
    fn open_block(&mut self, name: &'static str, atts: &Attributes) -> Result<(), TikaError> {
        if self.blocks.len() + 1 >= MAX_OPEN_BLOCKS {
            self.blocks.push(None);
            self.suppressed += 1;
            return Ok(());
        }
        self.blocks.push(Some(name));
        self.start(name, atts)
    }

    fn close_block(&mut self) -> Result<(), TikaError> {
        match self.blocks.pop() {
            Some(Some(name)) => self.end(name),
            Some(None) => {
                self.suppressed -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }

    fn visit(&mut self, events: &[Event<'_>]) -> Result<(), TikaError> {
        let mut i = 0;
        let mut links: Vec<String> = Vec::new();
        while i < events.len() {
            match &events[i] {
                Event::Start(tag) => match tag {
                    Tag::Paragraph => self.open_block("p", &Attributes::new())?,
                    Tag::Heading { level, .. } => {
                        self.open_block(heading_tag(*level), &Attributes::new())?
                    }
                    Tag::BlockQuote(_) => self.open_block("blockquote", &Attributes::new())?,
                    Tag::List(Some(start)) => {
                        let start = start.to_string();
                        let atts = if start == "1" {
                            Attributes::new()
                        } else {
                            attrs(&[("start", &start)])
                        };
                        self.open_block("ol", &atts)?
                    }
                    Tag::List(None) => self.open_block("ul", &Attributes::new())?,
                    Tag::Item => self.open_block("li", &Attributes::new())?,
                    Tag::CodeBlock(kind) => {
                        let mut literal = String::new();
                        i += 1;
                        while let Some(Event::Text(t)) = events.get(i) {
                            literal.push_str(t);
                            i += 1;
                        }
                        let info = match kind {
                            CodeBlockKind::Fenced(info) => Some(info.as_ref()),
                            CodeBlockKind::Indented => None,
                        };
                        self.emit_code_block(info, &literal)?;
                        // i is at the End(CodeBlock)
                    }
                    Tag::HtmlBlock => {
                        let mut literal = String::new();
                        i += 1;
                        while let Some(Event::Html(t) | Event::Text(t)) = events.get(i) {
                            literal.push_str(t);
                            i += 1;
                        }
                        // commonmark-java joins the lines without the last
                        // line end
                        if literal.ends_with('\n') {
                            literal.pop();
                        }
                        // raw html stays escaped text
                        self.start("p", &Attributes::new())?;
                        self.characters(&literal)?;
                        self.end("p")?;
                        self.extract_data_uris(&literal)?;
                    }
                    Tag::Table(alignments) => {
                        self.table = Some(Table {
                            alignments: alignments.clone(),
                            column: 0,
                            in_head: false,
                            body_open: false,
                        });
                        self.open_block("table", &Attributes::new())?;
                    }
                    Tag::TableHead => {
                        if let Some(t) = &mut self.table {
                            t.in_head = true;
                            t.column = 0;
                        }
                        self.start("thead", &Attributes::new())?;
                        self.start("tr", &Attributes::new())?;
                    }
                    Tag::TableRow => {
                        let open_body = self.table.as_mut().is_some_and(|t| {
                            t.column = 0;
                            !std::mem::replace(&mut t.body_open, true)
                        });
                        if open_body {
                            self.start("tbody", &Attributes::new())?;
                        }
                        self.start("tr", &Attributes::new())?;
                    }
                    Tag::TableCell => {
                        let (tag, align) = match &mut self.table {
                            Some(t) => {
                                let a = t.alignments.get(t.column).copied().and_then(alignment);
                                t.column += 1;
                                (if t.in_head { "th" } else { "td" }, a)
                            }
                            None => ("td", None),
                        };
                        let atts = match align {
                            Some(a) => attrs(&[("align", a)]),
                            None => Attributes::new(),
                        };
                        self.start(tag, &atts)?;
                    }
                    Tag::Emphasis => self.start("em", &Attributes::new())?,
                    Tag::Strong => self.start("strong", &Attributes::new())?,
                    Tag::Strikethrough => self.start("del", &Attributes::new())?,
                    Tag::Link {
                        link_type,
                        dest_url,
                        title,
                        ..
                    } => {
                        // commonmark-java's destination of an email
                        // autolink carries the scheme
                        let dest = if *link_type == LinkType::Email {
                            format!("mailto:{dest_url}")
                        } else {
                            dest_url.to_string()
                        };
                        let mut pairs = vec![("href", dest.as_str())];
                        if !title.is_empty() {
                            pairs.push(("title", title.as_ref()));
                        }
                        self.start("a", &attrs(&pairs))?;
                        links.push(dest);
                    }
                    Tag::Image {
                        link_type,
                        dest_url,
                        title,
                        ..
                    } => {
                        let dest = if *link_type == LinkType::Email {
                            format!("mailto:{dest_url}")
                        } else {
                            dest_url.to_string()
                        };
                        let (alt, next) = collect_text(events, i + 1);
                        i = next;
                        let mut pairs = vec![("src", dest.as_str())];
                        if !alt.is_empty() {
                            pairs.push(("alt", alt.as_str()));
                        }
                        if !title.is_empty() {
                            pairs.push(("title", title.as_ref()));
                        }
                        self.start("img", &attrs(&pairs))?;
                        self.end("img")?;
                        self.maybe_embed_data_uri(&dest)?;
                    }
                    // not enabled
                    _ => {}
                },
                Event::End(tag) => match tag {
                    TagEnd::Paragraph
                    | TagEnd::Heading(_)
                    | TagEnd::BlockQuote(_)
                    | TagEnd::List(_)
                    | TagEnd::Item => self.close_block()?,
                    TagEnd::Table => {
                        if self.table.take().is_some_and(|t| t.body_open) {
                            self.end("tbody")?;
                        }
                        self.close_block()?;
                    }
                    TagEnd::TableHead => {
                        self.end("tr")?;
                        self.end("thead")?;
                        if let Some(t) = &mut self.table {
                            t.in_head = false;
                        }
                    }
                    TagEnd::TableRow => self.end("tr")?,
                    TagEnd::TableCell => {
                        let head = self.table.as_ref().is_some_and(|t| t.in_head);
                        self.end(if head { "th" } else { "td" })?
                    }
                    TagEnd::Emphasis => self.end("em")?,
                    TagEnd::Strong => self.end("strong")?,
                    TagEnd::Strikethrough => self.end("del")?,
                    TagEnd::Link => {
                        self.end("a")?;
                        if let Some(dest) = links.pop() {
                            self.maybe_embed_data_uri(&dest)?;
                        }
                    }
                    _ => {}
                },
                Event::Text(t) => self.characters(t)?,
                Event::Code(t) => {
                    self.start("code", &Attributes::new())?;
                    self.characters(t)?;
                    self.end("code")?;
                }
                Event::InlineHtml(t) | Event::Html(t) => {
                    self.characters(t)?;
                    self.extract_data_uris(t)?;
                }
                Event::SoftBreak => self.characters("\n")?,
                Event::HardBreak => {
                    self.start("br", &Attributes::new())?;
                    self.end("br")?;
                }
                Event::Rule => {
                    self.start("hr", &Attributes::new())?;
                    self.end("hr")?;
                }
                _ => {}
            }
            i += 1;
        }
        Ok(())
    }

    /// `emitCodeBlock`: `<pre><code>`, the language as a class and any
    /// further fence info as `data-info`.
    fn emit_code_block(&mut self, info: Option<&str>, literal: &str) -> Result<(), TikaError> {
        let language = info.and_then(language);
        let class = language.map(|l| format!("language-{l}"));
        let mut pairs: Vec<(&str, &str)> = Vec::new();
        if let Some(c) = &class {
            pairs.push(("class", c));
        }
        if let Some(info) = info {
            let trimmed = java_trim(info);
            if !trimmed.is_empty() && Some(trimmed) != language {
                pairs.push(("data-info", trimmed));
            }
        }
        self.start("pre", &Attributes::new())?;
        self.start("code", &attrs(&pairs))?;
        self.characters(literal)?;
        self.end("code")?;
        self.end("pre")
    }

    /// `maybeEmbedDataURI`: a destination that is a `data:` URI; one that
    /// does not parse is skipped (Java's other failures propagate).
    fn maybe_embed_data_uri(&mut self, destination: &str) -> Result<(), TikaError> {
        if !destination.starts_with("data:") {
            return Ok(());
        }
        match self.data_uri.parse(destination) {
            Ok(d) => self.embed(&d),
            Err(e) if e.is_tika_exception() => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// `extractDataURIs`: the quoted `data:` URIs in raw HTML.
    fn extract_data_uris(&mut self, literal: &str) -> Result<(), TikaError> {
        for d in self.data_uri.extract(literal)? {
            self.embed(&d)?;
        }
        Ok(())
    }

    /// `embed`: an inline embedded document, through the context's
    /// extractor.
    fn embed(&mut self, data_uri: &DataURIScheme) -> Result<(), TikaError> {
        let mut m = Metadata::new_instance(Some(self.context));
        m.set(
            &tcp::EMBEDDED_RESOURCE_TYPE,
            EmbeddedResourceType::Inline.to_string().as_str(),
        );
        if let Some(media_type) = data_uri.get_media_type() {
            m.set(&http_headers::CONTENT_TYPE, media_type.as_str());
        }
        let extractor = get_embedded_document_extractor(self.context);
        if extractor.should_parse_embedded(&m, self.context)? {
            let mut tis = data_uri.get_input_stream();
            match extractor.parse_embedded(&mut tis, &mut *self.xhtml, &mut m, self.context, true) {
                Ok(()) => {}
                Err(e) if e.is_io_exception() => self.stream_exceptions.push(e),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

/// `collectText`: an image's inline content flattened to its alt text, and
/// the index of its `End(Image)`.
fn collect_text(events: &[Event<'_>], mut i: usize) -> (String, usize) {
    let mut alt = String::new();
    let mut depth = 0;
    while i < events.len() {
        match &events[i] {
            Event::End(TagEnd::Image) if depth == 0 => return (alt, i),
            Event::Start(Tag::Image { .. }) => depth += 1,
            Event::End(TagEnd::Image) => depth -= 1,
            Event::Text(t) | Event::Code(t) | Event::InlineHtml(t) => alt.push_str(t),
            Event::SoftBreak | Event::HardBreak => alt.push(' '),
            _ => {}
        }
        i += 1;
    }
    (alt, i)
}
