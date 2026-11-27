// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.extractor.ContainerExtractor`,
//! `EmbeddedResourceHandler` and `ParserContainerExtractor`.

use std::collections::BTreeSet;
use std::io;
use std::sync::Arc;

use crate::detect::{DefaultDetector, Detector};
use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::metadata::{Metadata, tika_core_properties};
use crate::mime::MediaType;
use crate::parser::{AutoDetectParser, ParseContext, Parser};
use crate::sax::{ContentHandler, DefaultHandler};

/// `EmbeddedResourceHandler`: called once for each resource in a
/// container. Shared (`Arc`) by every level of a recursive extraction, so
/// it collects through `&self`.
pub trait EmbeddedResourceHandler: Send + Sync {
    /// `handle(filename, mediaType, stream, parseContext)`; `filename` is
    /// `None` when unknown.
    fn handle(
        &self,
        filename: Option<&str>,
        media_type: &MediaType,
        tis: &mut TikaInputStream,
        context: &ParseContext,
    );
}

/// `ContainerExtractor`: lists the resources of a container file.
pub trait ContainerExtractor: Send + Sync {
    /// `isSupported(input, parseContext)`.
    fn is_supported(&self, tis: &mut TikaInputStream, context: &ParseContext) -> io::Result<bool>;

    /// `extract(stream, recurseExtractor, handler, parseContext)`: calls
    /// `handler` for each resource. With a `recurse` extractor, nested
    /// containers are also extracted (by it); without one they are plain
    /// resources. The stream is consumed but not closed.
    fn extract(
        &self,
        tis: &mut TikaInputStream,
        recurse: Option<Arc<dyn ContainerExtractor>>,
        handler: Arc<dyn EmbeddedResourceHandler>,
        context: &mut ParseContext,
    ) -> Result<(), TikaError>;
}

/// `ParserContainerExtractor`: runs a parser over the container with a
/// context parser that hands each embedded document to the handler
/// instead of parsing it.
#[derive(Clone)]
pub struct ParserContainerExtractor {
    parser: Arc<dyn Parser>,
    detector: Arc<dyn Detector>,
}

impl Default for ParserContainerExtractor {
    fn default() -> Self {
        Self::new()
    }
}

impl ParserContainerExtractor {
    /// `new ParserContainerExtractor()`: an `AutoDetectParser` and a
    /// `DefaultDetector`.
    pub fn new() -> Self {
        Self::with(
            Arc::new(AutoDetectParser::new()),
            Arc::new(DefaultDetector::new()),
        )
    }

    /// `new ParserContainerExtractor(parser, detector)`.
    pub fn with(parser: Arc<dyn Parser>, detector: Arc<dyn Detector>) -> Self {
        ParserContainerExtractor { parser, detector }
    }
}

impl ContainerExtractor for ParserContainerExtractor {
    fn is_supported(&self, tis: &mut TikaInputStream, context: &ParseContext) -> io::Result<bool> {
        let media_type = self
            .detector
            .detect(Some(tis), &mut context.new_metadata(), context)?;
        Ok(self
            .parser
            .get_supported_types(context)
            .contains(&media_type))
    }

    /// Leaves its [`RecursiveParser`] as the context's parser, as Java.
    fn extract(
        &self,
        tis: &mut TikaInputStream,
        recurse: Option<Arc<dyn ContainerExtractor>>,
        handler: Arc<dyn EmbeddedResourceHandler>,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let recursive: Arc<dyn Parser> = Arc::new(RecursiveParser {
            parser: Arc::clone(&self.parser),
            detector: Arc::clone(&self.detector),
            extractor: recurse,
            handler,
        });
        context.set(Some(recursive));
        let mut metadata = context.new_metadata();
        match self
            .parser
            .parse(tis, &mut DefaultHandler, &mut metadata, context)
        {
            Err(e) if e.is_sax_exception() => {
                Err(TikaError::tika("Unexpected SAX exception").with_source(e))
            }
            result => result,
        }
    }
}

/// `ParserContainerExtractor.RecursiveParser`: the context parser during
/// an extraction. A `StatefulParser` around the extractor's parser.
///
/// Java keeps the context `extract` was given and uses it in place of the
/// one `parse` receives; here `parse` uses its own, which is the same
/// object whenever the container parser passes its context on.
struct RecursiveParser {
    parser: Arc<dyn Parser>,
    detector: Arc<dyn Detector>,
    extractor: Option<Arc<dyn ContainerExtractor>>,
    handler: Arc<dyn EmbeddedResourceHandler>,
}

impl Parser for RecursiveParser {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.parser.get_supported_types(context)
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        _ignored: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let filename = metadata
            .get(&tika_core_properties::RESOURCE_NAME_KEY)
            .map(str::to_string);
        let media_type = self.detector.detect(Some(tis), metadata, context)?;
        match &self.extractor {
            None => self
                .handler
                .handle(filename.as_deref(), &media_type, tis, context),
            Some(extractor) => {
                let file = tis.get_file()?;
                {
                    let mut copy = TikaInputStream::from_path(&file)?;
                    self.handler
                        .handle(filename.as_deref(), &media_type, &mut copy, context);
                    copy.close()?;
                }
                extractor.extract(
                    tis,
                    Some(Arc::clone(extractor)),
                    Arc::clone(&self.handler),
                    context,
                )?;
            }
        }
        Ok(())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.extractor.ParserContainerExtractor$RecursiveParser"
    }

    fn wrapped_parser(&self) -> Option<Arc<dyn Parser>> {
        Some(Arc::clone(&self.parser))
    }

    fn is_stateful(&self) -> bool {
        true
    }
}
