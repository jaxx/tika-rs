// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.AutoDetectParser`,
//! `AutoDetectParserConfig`, `ParsingIntent` and `MetadataOnlyParse`.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use crate::config::TempLimits;
use crate::detect::{DefaultDetector, Detector};
use crate::digest;
use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::metadata::{Metadata, http_headers};
use crate::mime::{MediaType, MediaTypeRegistry};
use crate::parser::hook::{ParseHooks, Run};
use crate::parser::{
    CompositeParser, DefaultParser, ParseContext, ParseRecord, Parser, RecursiveParserWrapper,
};
use crate::sax::{
    ContentHandler, ContentHandlerDecoratorFactory, NoopContentHandlerDecoratorFactory,
    SecureContentHandler,
};

/// `ParsingIntent`: a context marker telling detectors that a parse
/// follows detection (so they may keep work for the parser).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParsingIntent {
    /// `WILL_PARSE`.
    WillParse,
}

/// `MetadataOnlyParse`: a context marker telling [`AutoDetectParser`] to
/// detect the type but skip the content parse.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MetadataOnlyParse;

impl MetadataOnlyParse {
    /// `INSTANCE`.
    pub const INSTANCE: MetadataOnlyParse = MetadataOnlyParse;
}

/// `AutoDetectParserConfig`: how [`AutoDetectParser`] wraps the caller's
/// handler, and whether an empty stream fails.
#[derive(Debug, Clone)]
pub struct AutoDetectParserConfig {
    content_handler_decorator_factory: Arc<dyn ContentHandlerDecoratorFactory>,
    throw_on_zero_bytes: bool,
}

impl Default for AutoDetectParserConfig {
    /// `DEFAULT`: no decoration, an empty stream fails.
    fn default() -> Self {
        AutoDetectParserConfig {
            content_handler_decorator_factory: Arc::new(NoopContentHandlerDecoratorFactory),
            throw_on_zero_bytes: true,
        }
    }
}

impl AutoDetectParserConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_content_handler_decorator_factory(
        &mut self,
        factory: Arc<dyn ContentHandlerDecoratorFactory>,
    ) {
        self.content_handler_decorator_factory = factory;
    }

    pub fn get_content_handler_decorator_factory(
        &self,
    ) -> &Arc<dyn ContentHandlerDecoratorFactory> {
        &self.content_handler_decorator_factory
    }

    pub fn set_throw_on_zero_bytes(&mut self, throw_on_zero_bytes: bool) {
        self.throw_on_zero_bytes = throw_on_zero_bytes;
    }

    pub fn get_throw_on_zero_bytes(&self) -> bool {
        self.throw_on_zero_bytes
    }
}

/// Detects each document's type, then parses it as [`CompositeParser`]
/// does, through a [`SecureContentHandler`]. Seeds the context so that
/// embedded documents find a parser and a detector.
#[derive(Clone)]
pub struct AutoDetectParser {
    composite: CompositeParser,
    detector: Arc<dyn Detector>,
    config: AutoDetectParserConfig,
    parse_hooks: Option<Arc<ParseHooks>>,
}

impl fmt::Debug for AutoDetectParser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AutoDetectParser")
            .field("composite", &self.composite)
            .field("detector", &self.detector)
            .field("config", &self.config)
            .finish()
    }
}

impl Default for AutoDetectParser {
    fn default() -> Self {
        Self::new()
    }
}

impl AutoDetectParser {
    /// `new AutoDetectParser()`: a [`DefaultDetector`] and a
    /// [`DefaultParser`].
    pub fn new() -> Self {
        Self::with_detector(Arc::new(DefaultDetector::new()))
    }

    /// `new AutoDetectParser(detector)`: that detector, a [`DefaultParser`].
    pub fn with_detector(detector: Arc<dyn Detector>) -> Self {
        Self::with_detector_and_parsers(detector, vec![Arc::new(DefaultParser::new())])
    }

    /// `new AutoDetectParser(parsers...)`: a [`DefaultDetector`] and these.
    pub fn with_parsers(parsers: Vec<Arc<dyn Parser>>) -> Self {
        Self::with_detector_and_parsers(Arc::new(DefaultDetector::new()), parsers)
    }

    /// `new AutoDetectParser(detector, parsers...)`: the default registry,
    /// the default config.
    pub fn with_detector_and_parsers(
        detector: Arc<dyn Detector>,
        parsers: Vec<Arc<dyn Parser>>,
    ) -> Self {
        AutoDetectParser {
            composite: CompositeParser::with_default_registry(parsers),
            detector,
            config: AutoDetectParserConfig::default(),
            parse_hooks: None,
        }
    }

    /// `new AutoDetectParser(registry, parser, detector, config)`. Java
    /// takes the fallback from `parser` when it is a `DefaultParser`; a
    /// `dyn Parser` cannot be asked, so pass it (`DefaultParser`'s is an
    /// `EmptyParser`, the fallback when `None`).
    pub fn with_config(
        registry: MediaTypeRegistry,
        parser: Arc<dyn Parser>,
        fallback: Option<Arc<dyn Parser>>,
        detector: Arc<dyn Detector>,
        config: AutoDetectParserConfig,
    ) -> Self {
        let mut composite = CompositeParser::new(registry, vec![parser]);
        if let Some(f) = fallback {
            composite.set_fallback(f);
        }
        AutoDetectParser {
            composite,
            detector,
            config,
            parse_hooks: None,
        }
    }

    /// `build(parser, detector, config)`: over `parser`, with its registry.
    pub fn build(
        parser: Arc<CompositeParser>,
        detector: Arc<dyn Detector>,
        config: AutoDetectParserConfig,
    ) -> Self {
        let registry = parser.get_media_type_registry().clone();
        Self::with_config(registry, parser, None, detector, config)
    }

    pub fn get_detector(&self) -> &Arc<dyn Detector> {
        &self.detector
    }

    pub fn set_detector(&mut self, detector: Arc<dyn Detector>) {
        self.detector = detector;
    }

    pub fn get_auto_detect_parser_config(&self) -> &AutoDetectParserConfig {
        &self.config
    }

    pub fn set_auto_detect_parser_config(&mut self, config: AutoDetectParserConfig) {
        self.config = config;
    }

    /// `setParseHooks(parseHooks)`: hooks set at config load, seeded into
    /// each parse's context.
    pub fn set_parse_hooks(&mut self, parse_hooks: Option<Arc<ParseHooks>>) {
        self.parse_hooks = parse_hooks;
    }

    /// `getParseHooks()`.
    pub fn get_parse_hooks(&self) -> Option<&Arc<ParseHooks>> {
        self.parse_hooks.as_ref()
    }

    /// The [`CompositeParser`] this is (Java: the superclass).
    pub fn as_composite(&self) -> &CompositeParser {
        &self.composite
    }

    /// [`as_composite`](Self::as_composite), mutably.
    pub fn as_composite_mut(&mut self) -> &mut CompositeParser {
        &mut self.composite
    }

    /// `parse(tis, handler, metadata)`: in a fresh context.
    pub fn parse_default(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
    ) -> Result<(), TikaError> {
        let mut context = ParseContext::new();
        context.set::<Arc<dyn Parser>>(Some(Arc::new(self.clone())));
        self.parse(tis, handler, metadata, &mut context)
    }

    /// `decorateHandler`: only the top-level document's handler is
    /// decorated.
    fn decorate_handler<'h>(
        &self,
        handler: &'h mut dyn ContentHandler,
        metadata: &Metadata,
        context: &ParseContext,
    ) -> Box<dyn ContentHandler + 'h> {
        // under the RecursiveParserWrapper every document's handler is
        // decorated; otherwise only the top level's
        let decorate = RecursiveParserWrapper::is_secure_handler_in(context)
            || context
                .get::<ParseRecord>()
                .is_none_or(|r| r.get_depth() == 0);
        if decorate {
            self.config.content_handler_decorator_factory.decorate(
                Box::new(handler),
                metadata,
                context,
            )
        } else {
            Box::new(handler)
        }
    }

    /// `initializeEmbeddedParserAndDetector`: unless the caller set them,
    /// embedded documents get this parser and its detector. The context
    /// holds a copy of this parser (Java: the parser itself).
    fn initialize_embedded_parser_and_detector(&self, context: &mut ParseContext) {
        if context.get::<Arc<dyn Parser>>().is_none() {
            context.set::<Arc<dyn Parser>>(Some(Arc::new(self.clone())));
        }
        if context.get::<Arc<dyn Detector>>().is_none() {
            context.set(Some(Arc::clone(&self.detector)));
        }
    }
}

impl Parser for AutoDetectParser {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.composite.get_supported_types(context)
    }

    /// Budgets temp files, digests if configured, detects the type into
    /// `Content-Type`, then (unless [`MetadataOnlyParse`]) fails an empty
    /// stream (when configured) and parses through a
    /// [`SecureContentHandler`], whose zip-bomb errors become
    /// `TikaException("Zip bomb detected!")`.
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        TempLimits::seed_budget(Some(context));
        TempLimits::apply(Some(tis), Some(context))?;
        digest::maybe_digest(tis, metadata, context)?;
        context.set(Some(ParsingIntent::WillParse));

        let type_ = self.detector.detect(Some(tis), metadata, context)?;
        metadata.set(&http_headers::CONTENT_TYPE, type_.to_string().as_str());

        if context.get::<MetadataOnlyParse>().is_some() {
            return Ok(());
        }
        if tis.get_open_container().is_none() && self.config.throw_on_zero_bytes {
            tis.mark(1);
            if tis.read_byte()?.is_none() {
                return Err(TikaError::zero_byte_file("InputStream must have > 0 bytes"));
            }
            tis.reset()?;
        }
        let mut decorated = self.decorate_handler(handler, metadata, context);
        let mut sch = SecureContentHandler::new_instance(&mut *decorated, tis, Some(context));

        self.initialize_embedded_parser_and_detector(context);
        // every document, top-level or embedded, enters here once: the
        // hooks' seam
        let seeded = self.parse_hooks.is_some() && context.get::<ParseHooks>().is_none();
        if seeded {
            context.set_arc(self.parse_hooks.clone());
        }
        let hooks = context.get_arc::<ParseHooks>();
        let top_level = hooks.is_some() && context.get::<Run>().is_none();
        if top_level {
            context.set(Some(Run::new()));
        }
        let run = hooks.as_ref().and(context.get_arc::<Run>());
        let parent = run.as_ref().and_then(|r| r.enter(metadata));
        let mut failed = true;
        let result = 'body: {
            if top_level
                && let Some(h) = &hooks
                && let Err(e) = h.start(metadata, context)
            {
                break 'body Err(e);
            }
            let pinned = match &hooks {
                Some(h) => match h.pin(&type_, metadata, tis, context) {
                    Ok(p) => p,
                    Err(e) => break 'body Err(e),
                },
                None => None,
            };
            let parsed = match self.composite.parse(tis, &mut sch, metadata, context) {
                Err(e) if e.is_sax_exception() => Err(match sch.throw_if_cause_of(e) {
                    Ok(e) | Err(e) => e,
                }),
                r => r,
            };
            if parsed.is_err() {
                break 'body parsed;
            }
            failed = false;
            if let (Some(h), Some(p)) = (&hooks, pinned) {
                h.offer(&type_, metadata, parent.as_ref(), &p, context);
            }
            Ok(())
        };
        // Java's finally
        if let Some(run) = &run {
            run.exit(metadata);
        }
        if top_level && let Some(h) = &hooks {
            h.end(metadata, failed, context);
            context.set::<Run>(None);
            if seeded {
                context.set::<ParseHooks>(None);
            }
        }
        result
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.AutoDetectParser"
    }

    fn component_parsers(&self) -> Option<Vec<Arc<dyn Parser>>> {
        self.composite.component_parsers()
    }
}
