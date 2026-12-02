// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.Parser`, `EmptyParser` and
//! `ParserDecorator` (with its `MimeFilteringDecorator`).

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::mime::MediaType;
use crate::parser::ParseContext;
use crate::parser::enricher::{ContentEnricher, TextRecognizer};
use crate::sax::{ContentHandler, XhtmlContentHandler};

/// `org.apache.tika.parser.Parser`: turns a document into XHTML SAX events
/// (into `handler`) and metadata.
///
/// `parse` takes the context mutably: Java parsers store per-parse state
/// in it (`ParseRecord`, `ParseTimeout`, caches). A parse that wants no
/// content passes a [`DefaultHandler`](crate::sax::DefaultHandler) where
/// Java may pass `null`.
pub trait Parser: Send + Sync {
    /// `getSupportedTypes(context)`.
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType>;

    /// `parse(tis, handler, metadata, context)`.
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError>;

    /// Java `getClass().getName()`. It reaches metadata
    /// (`X-TIKA:Parsed-By`), so a ported parser returns its Java class
    /// name; the default is the Rust type path.
    fn class_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }

    /// `ParserDecorator.getWrappedParser()`: the parser a decorator wraps;
    /// `None` for a parser that is not a decorator.
    fn wrapped_parser(&self) -> Option<Arc<dyn Parser>> {
        None
    }

    /// `ParserDecorator.getDecorationName()`.
    fn decoration_name(&self) -> Option<&str> {
        None
    }

    /// `instanceof CompositeParser`: its component parsers
    /// (`getAllComponentParsers()`); `None` for a parser that is not a
    /// composite.
    fn component_parsers(&self) -> Option<Vec<Arc<dyn Parser>>> {
        None
    }

    /// `instanceof ContentEnricher`: a parser that only adds to what
    /// another produced (OCR, captioning); it fills only types no other
    /// parser claims. By default, whether it is a
    /// [`ContentEnricher`](crate::parser::enricher::ContentEnricher).
    fn is_content_enricher(&self) -> bool {
        self.as_content_enricher().is_some()
    }

    /// `instanceof ContentEnricher`, as the enricher. A
    /// [text recognizer](Self::as_text_recognizer) is one.
    fn as_content_enricher(&self) -> Option<&dyn ContentEnricher> {
        self.as_text_recognizer().map(|r| r as &dyn ContentEnricher)
    }

    /// `instanceof TextRecognizer`, as the recognizer.
    fn as_text_recognizer(&self) -> Option<&dyn TextRecognizer> {
        None
    }

    /// `instanceof AbstractEncodingDetectorParser`: the encoding-detector
    /// slot this parser holds, which loaders fill with the configured
    /// detector ([`inject_encoding_detector`](crate::parser::inject_encoding_detector)).
    fn as_encoding_detector_parser(
        &self,
    ) -> Option<&crate::parser::AbstractEncodingDetectorParser> {
        None
    }

    /// `instanceof ParserDecorator.MimeFilteringDecorator`.
    fn as_mime_filtering_decorator(&self) -> Option<&MimeFilteringDecorator> {
        None
    }

    /// `instanceof DefaultParser`: a composite of the parsers found on the
    /// class path (its [`component_parsers`](Self::component_parsers)).
    fn is_default_parser(&self) -> bool {
        false
    }

    /// `instanceof StatefulParser`: a decorator holding per-parse state,
    /// which must not be reused as a stateless parser (its
    /// [`wrapped_parser`](Self::wrapped_parser) is).
    fn is_stateful(&self) -> bool {
        false
    }
}

/// `ContentEnrichers.isEnricher(parser)`: under any decorators, an
/// enricher?
pub fn is_enricher(parser: &dyn Parser) -> bool {
    match parser.wrapped_parser() {
        Some(mut p) => {
            while let Some(inner) = p.wrapped_parser() {
                p = inner;
            }
            p.is_content_enricher()
        }
        None => parser.is_content_enricher(),
    }
}

/// `EmptyParser`: supports nothing, writes an empty XHTML document.
#[derive(Debug, Default, Clone, Copy)]
pub struct EmptyParser;

impl EmptyParser {
    /// `EmptyParser.INSTANCE`.
    pub const INSTANCE: EmptyParser = EmptyParser;

    /// The shared parse body, for parsers that act as an `EmptyParser`
    /// subclass.
    pub fn parse_empty(
        handler: &mut dyn ContentHandler,
        metadata: &Metadata,
        context: &ParseContext,
    ) -> Result<(), TikaError> {
        let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
        xhtml.start_document()?;
        xhtml.end_document()
    }
}

impl Parser for EmptyParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::new()
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        EmptyParser::parse_empty(handler, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.EmptyParser"
    }
}

/// `ParserDecorator`: a parser that passes everything to another. Java
/// code subclasses it to change one method; in Rust a type implements
/// [`Parser`] and returns the inner parser from
/// [`wrapped_parser`](Parser::wrapped_parser).
#[derive(Clone)]
pub struct ParserDecorator {
    parser: Arc<dyn Parser>,
}

impl std::fmt::Debug for ParserDecorator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParserDecorator")
            .field("parser", &self.parser.class_name())
            .finish()
    }
}

impl ParserDecorator {
    pub fn new(parser: Arc<dyn Parser>) -> Self {
        ParserDecorator { parser }
    }

    /// `withTypes(parser, types)`: claims exactly `types`.
    pub fn with_types(parser: Arc<dyn Parser>, types: BTreeSet<MediaType>) -> Arc<dyn Parser> {
        Arc::new(MimeFilteringDecorator::new(parser, Some(types), None))
    }

    /// `withFallbacks(parsers, types)` (deprecated in Java): a
    /// [`FallbackParser`](crate::parser::multiple::FallbackParser) over the
    /// default registry keeping all metadata, claiming `types` unless empty.
    pub fn with_fallbacks(
        parsers: Vec<Arc<dyn Parser>>,
        types: BTreeSet<MediaType>,
    ) -> Arc<dyn Parser> {
        use crate::parser::multiple::{FallbackParser, MetadataPolicy};
        let registry = crate::mime::MediaTypeRegistry::get_default_registry().clone();
        let p: Arc<dyn Parser> = Arc::new(FallbackParser::new(
            Some(registry),
            MetadataPolicy::KeepAll,
            parsers,
        ));
        if types.is_empty() {
            return p;
        }
        Self::with_types(p, types)
    }

    /// `withoutTypes(parser, excludeTypes)`: the parser's types minus
    /// `exclude_types`.
    pub fn without_types(
        parser: Arc<dyn Parser>,
        exclude_types: BTreeSet<MediaType>,
    ) -> Arc<dyn Parser> {
        Arc::new(MimeFilteringDecorator::new(
            parser,
            None,
            Some(exclude_types),
        ))
    }

    /// `withMimeFilters(parser, include, exclude)`: the parser itself when
    /// both are empty.
    pub fn with_mime_filters(
        parser: Arc<dyn Parser>,
        include_types: Option<BTreeSet<MediaType>>,
        exclude_types: Option<BTreeSet<MediaType>>,
    ) -> Arc<dyn Parser> {
        let empty = |s: &Option<BTreeSet<MediaType>>| s.as_ref().is_none_or(BTreeSet::is_empty);
        if empty(&include_types) && empty(&exclude_types) {
            return parser;
        }
        Arc::new(MimeFilteringDecorator::new(
            parser,
            include_types,
            exclude_types,
        ))
    }

    /// `getWrappedParser()`.
    pub fn get_wrapped_parser(&self) -> &Arc<dyn Parser> {
        &self.parser
    }
}

impl Parser for ParserDecorator {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.parser.get_supported_types(context)
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.parser.parse(tis, handler, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.ParserDecorator"
    }

    fn wrapped_parser(&self) -> Option<Arc<dyn Parser>> {
        Some(Arc::clone(&self.parser))
    }
}

/// `ParserDecorator.MimeFilteringDecorator`: limits the types a parser
/// claims, by an include and/or an exclude set.
#[derive(Clone)]
pub struct MimeFilteringDecorator {
    parser: Arc<dyn Parser>,
    include_types: BTreeSet<MediaType>,
    exclude_types: BTreeSet<MediaType>,
}

impl std::fmt::Debug for MimeFilteringDecorator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MimeFilteringDecorator")
            .field("parser", &self.parser.class_name())
            .field("include_types", &self.include_types)
            .field("exclude_types", &self.exclude_types)
            .finish()
    }
}

impl MimeFilteringDecorator {
    pub fn new(
        parser: Arc<dyn Parser>,
        include_types: Option<BTreeSet<MediaType>>,
        exclude_types: Option<BTreeSet<MediaType>>,
    ) -> Self {
        MimeFilteringDecorator {
            parser,
            include_types: include_types.unwrap_or_default(),
            exclude_types: exclude_types.unwrap_or_default(),
        }
    }

    pub fn get_include_types(&self) -> &BTreeSet<MediaType> {
        &self.include_types
    }

    pub fn get_exclude_types(&self) -> &BTreeSet<MediaType> {
        &self.exclude_types
    }
}

impl Parser for MimeFilteringDecorator {
    /// The include set minus the excludes; without an include set, the
    /// parser's own types minus the excludes.
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        let base = if self.include_types.is_empty() {
            self.parser.get_supported_types(context)
        } else {
            self.include_types.clone()
        };
        base.difference(&self.exclude_types).cloned().collect()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.parser.parse(tis, handler, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.ParserDecorator$MimeFilteringDecorator"
    }

    fn wrapped_parser(&self) -> Option<Arc<dyn Parser>> {
        Some(Arc::clone(&self.parser))
    }

    fn decoration_name(&self) -> Option<&str> {
        Some("Mime Filtering")
    }

    fn as_mime_filtering_decorator(&self) -> Option<&MimeFilteringDecorator> {
        Some(self)
    }
}
