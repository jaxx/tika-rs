// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.JSoupParser`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io::Read;
use std::rc::Rc;
use std::sync::Arc;

use tika_core::detect::{BomDetector, EncodingDetector};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::java::java_trim;
use tika_core::java::net::JavaUrl;
use tika_core::java::nio::charset::Charset;
use tika_core::java::nio::decoder::CharsetDecoder;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties as tcp};
use tika_core::mime::MediaType;
use tika_core::parser::{AbstractEncodingDetectorParser, ParseContext, Parser};
use tika_core::sax::{Attributes, ContentHandler, SaxResult};

use crate::dom::{self, Document, NodeKind};
use crate::html_handler::{HtmlHandler, collect_inline};
use crate::xhtml_downgrade_handler::XhtmlDowngradeHandler;
use crate::{DefaultHtmlMapper, HtmlMapper, JsoupFilter};

/// `DEFAULT_CHARSET`: when the encoding detector has no answer.
fn default_charset() -> Charset {
    Charset::for_name("US-ASCII").expect("a JDK charset")
}

fn xhtml() -> MediaType {
    MediaType::new("application", "xhtml+xml")
}

fn wap_xhtml() -> MediaType {
    MediaType::new("application", "vnd.wap.xhtml+xml")
}

fn x_asp() -> MediaType {
    MediaType::new("application", "x-asp")
}

/// `JSoupParser.Config`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Config {
    pub extract_scripts: bool,
}

/// `JSoupParser` (`jsoup-parser`): HTML (and XHTML, ASP, XUL and ASX
/// documents, which are rarely well-formed) through an HTML5 tree builder
/// emulating jsoup (see [`dom`]), emitted as Tika's XHTML via
/// `HtmlHandler` and the [`HtmlMapper`].
#[derive(Debug, Clone, Default)]
pub struct JSoupParser {
    encoding_detector: AbstractEncodingDetectorParser,
    extract_scripts: bool,
}

impl JSoupParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// `new JSoupParser(encodingDetector)`.
    pub fn with_encoding_detector(encoding_detector: Arc<dyn EncodingDetector>) -> Self {
        JSoupParser {
            encoding_detector: AbstractEncodingDetectorParser::with_encoding_detector(
                encoding_detector,
            ),
            extract_scripts: false,
        }
    }

    /// `new JSoupParser(config)`.
    pub fn with_config(config: Config) -> Self {
        JSoupParser {
            extract_scripts: config.extract_scripts,
            ..Self::default()
        }
    }

    /// `isExtractScripts()`.
    pub fn is_extract_scripts(&self) -> bool {
        self.extract_scripts
    }

    /// `setExtractScripts`: whether script content is extracted (as
    /// `MACRO` embedded documents). Default false.
    pub fn set_extract_scripts(&mut self, extract_scripts: bool) {
        self.extract_scripts = extract_scripts;
    }

    /// `parseInline`: HTML that is part of another document (a message
    /// body, a help topic, a rich-text field). As [`Parser::parse`], but no
    /// [`JsoupFilter`] runs.
    pub fn parse_inline(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.parse_with(tis, handler, metadata, context, false)
    }

    /// `parseString`: already-decoded HTML that is part of another document
    /// (a message body, an e-book). As [`parse_inline`](Self::parse_inline).
    pub fn parse_string(
        &self,
        html: &str,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mapper = html_mapper(context);
        let document = dom::parse(html);
        self.emit(&document, mapper, None, handler, metadata, context)
    }

    fn parse_with(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
        run_filters: bool,
    ) -> Result<(), TikaError> {
        let detector = self.encoding_detector.get_encoding_detector_for(context);
        let results = detector.detect(Some(tis), metadata, context)?;
        let (charset, decode_as) = results.first().map_or_else(
            || (default_charset(), default_charset()),
            |r| (r.get_charset(), r.get_decode_as()),
        );
        if decode_as != charset {
            metadata.set(&tcp::DECODED_CHARSET, decode_as.name());
        }
        let previous = metadata.get(&*http_headers::CONTENT_TYPE);
        let content_type = match previous {
            None => Some(MediaType::new("text", "html")),
            Some(p) if p.starts_with("text/html") => Some(MediaType::new("text", "html")),
            Some(p) if p.starts_with("application/xhtml+xml") => Some(xhtml()),
            Some(p) if p.starts_with("application/vnd.wap.xhtml+xml") => Some(wap_xhtml()),
            Some(p) if p.starts_with("application/x-asp") => Some(x_asp()),
            Some(_) => None,
        };
        if let Some(t) = content_type {
            metadata.set(
                &http_headers::CONTENT_TYPE,
                t.with_param("charset", charset.name()).as_str(),
            );
        }
        // deprecated, see TIKA-431
        metadata.set(&http_headers::CONTENT_ENCODING, charset.name());
        let mapper = html_mapper(context);
        tis.set_close_shield();
        let html = read_html(tis, decode_as);
        tis.remove_close_shield();
        let document = dom::parse(&html?);
        let filter = if run_filters {
            context.get::<Arc<dyn JsoupFilter>>().cloned()
        } else {
            None
        };
        self.emit(&document, mapper, filter, handler, metadata, context)
    }

    /// Runs the handler chain over `document` (filtered first, when a
    /// filter is given) and writes the metadata it gathers back.
    fn emit(
        &self,
        document: &Document,
        mapper: Arc<dyn HtmlMapper>,
        filter: Option<Arc<dyn JsoupFilter>>,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        // HtmlHandler's constructor sets the default base URL; Java builds
        // the handler before filtering, so the filter sees it
        default_base_url(metadata);
        let mut inline = None;
        let filtered;
        let document = match filter {
            Some(filter) => {
                // a filter may drop scripts, data: URIs and iframes: they
                // are extracted from the page as parsed
                inline = Some(collect_inline(document, self.extract_scripts));
                filtered = filter.filter(document.clone(), metadata, context);
                &filtered
            }
            None => document,
        };
        let shared = Rc::new(RefCell::new(std::mem::take(metadata)));
        let result = {
            let mut html_handler = HtmlHandler::new(
                mapper,
                handler,
                Rc::clone(&shared),
                context,
                self.extract_scripts,
            );
            if let Some(inline) = inline {
                html_handler.defer_inline(inline);
            }
            let mut xhtml = XhtmlDowngradeHandler::new(html_handler);
            xhtml.start_document().and_then(|()| {
                let traversed = emit_nodes(document, &mut xhtml);
                // finally: the document is ended either way
                let ended = xhtml.end_document();
                ended.and(traversed)
            })
        };
        *metadata = shared.take();
        result
    }
}

/// `context.get(HtmlMapper.class, new DefaultHtmlMapper())`.
fn html_mapper(context: &ParseContext) -> Arc<dyn HtmlMapper> {
    context
        .get::<Arc<dyn HtmlMapper>>()
        .cloned()
        .unwrap_or_else(|| Arc::new(DefaultHtmlMapper))
}

/// `HtmlHandler`'s default base URL: without a `Content-Location`, the
/// resource name when it is a URL.
fn default_base_url(metadata: &mut Metadata) {
    if metadata.get(&*http_headers::CONTENT_LOCATION).is_none()
        && let Some(name) = metadata
            .get(&*tcp::RESOURCE_NAME_KEY)
            .map(|n| java_trim(n).to_string())
        && JavaUrl::parse(&name).is_ok()
    {
        metadata.set(&http_headers::CONTENT_LOCATION, name.as_str());
    }
}

/// The stream decoded as jsoup reads it for `decode_as`: past a BOM foreign
/// to it; for a JDK charset, a BOM left switches to the charset it names
/// (`DataUtil.detectCharsetFromBom`). Malformed input is replaced.
fn read_html(tis: &mut TikaInputStream, decode_as: Charset) -> Result<String, TikaError> {
    BomDetector::skip_foreign_bom(tis, decode_as)?;
    let mut bytes = Vec::new();
    tis.read_to_end(&mut bytes)?;
    let mut charset = decode_as;
    let mut start = 0;
    if Charset::is_supported(decode_as.name()).unwrap_or(false) {
        let bom = |name: &str| Charset::for_name(name).expect("a JDK charset");
        if bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF])
            || bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00])
        {
            // the UTF-32 and UTF-16 decoders read the BOM themselves
            charset = bom("UTF-32");
        } else if bytes.starts_with(&[0xFE, 0xFF]) || bytes.starts_with(&[0xFF, 0xFE]) {
            charset = bom("UTF-16");
        } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            charset = bom("UTF-8");
            start = 3;
        }
    }
    let mut decoder = CharsetDecoder::new(charset)
        .ok_or_else(|| TikaError::tika(format!("Unsupported charset: {}", charset.name())))?;
    let mut html = String::new();
    decoder.decode(&bytes[start..], true, &mut html);
    Ok(html)
}

/// `TikaNodeFilter`: the document's nodes as SAX events: text and data as
/// characters, every other node as an element named by `nodeName()` with
/// its jsoup attributes. A comment holding `[CDATA[...]]` (jsoup reads
/// CDATA in HTML content as a bogus comment) gives its text.
fn emit_nodes(document: &Document, handler: &mut dyn ContentHandler) -> SaxResult {
    let cell = RefCell::new(handler);
    document.traverse(
        &mut |d, id| {
            let mut handler = cell.borrow_mut();
            match &d.node(id).kind {
                NodeKind::Text(t) => {
                    if !t.is_empty() {
                        handler.characters(t)?;
                    }
                    return Ok(true);
                }
                NodeKind::Comment(data) if data.starts_with("[CDATA[") => {
                    let end = if data.ends_with("]]") {
                        data.len() - 2
                    } else {
                        data.len()
                    };
                    // a bogus comment ends at the first '>': a section
                    // holding one is cut there
                    if end > 7 {
                        handler.characters(&data[7..end])?;
                    }
                    return Ok(false);
                }
                _ => {}
            }
            let mut attributes = Attributes::new();
            for (key, value) in d.attributes(id) {
                attributes.add_attribute("", &key, &key, "", &value);
            }
            let name = d.node_name(id);
            handler.start_element("", &name, &name, &attributes)?;
            Ok(true)
        },
        &mut |d, id| {
            if matches!(d.node(id).kind, NodeKind::Text(_)) {
                return Ok(());
            }
            let name = d.node_name(id);
            cell.borrow_mut().end_element("", &name, &name)
        },
    )
}

impl Parser for JSoupParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [
            MediaType::new("text", "html"),
            xhtml(),
            wap_xhtml(),
            x_asp(),
            // XUL leans on entities from chrome:// DTDs, which strict XML
            // parsing rejects
            MediaType::new("application", "vnd.mozilla.xul+xml"),
            // ASX playlists are rarely well-formed: mixed-case tags,
            // unclosed REFs, raw '&', no declaration
            MediaType::new("application", "x-ms-asx"),
        ]
        .into_iter()
        .collect()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.parse_with(tis, handler, metadata, context, true)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.html.JSoupParser"
    }

    fn as_encoding_detector_parser(&self) -> Option<&AbstractEncodingDetectorParser> {
        Some(&self.encoding_detector)
    }
}
