// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.extractor.ParsingEmbeddedDocumentExtractor`.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use crate::config::{ParseTimeout, TempLimits};
use crate::error::{EmbeddedLimitType, TikaError};
use crate::extractor::{DocumentSelector, EmbeddedDocumentExtractor};
use crate::io::TikaInputStream;
use crate::java::io::FilenameFilter;
use crate::java::java_is_blank;
use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::parser::{DelegatingParser, ParseContext, ParseRecord, Parser};
use crate::sax::{
    Attributes, BodyContentHandler, ContentHandler, EmbeddedContentHandler, SaxOutputConfig, XHTML,
    XhtmlBalancingHandler,
};

/// Java's `new IOException(cause)`: the message is the cause's
/// `toString()`, and the cause stays reachable. (Keeps the Tika error from
/// being unwrapped back out of the `io::Error`.)
#[derive(Debug)]
struct IoCause(TikaError);

impl fmt::Display for IoCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.java_to_string())
    }
}

impl Error for IoCause {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}

/// Parses each embedded document with the context's parser (through a
/// [`DelegatingParser`]), inside the container's output: the document's
/// body only, in a `<div class="package-entry">` when `output_html`.
/// Enforces the [`ParseRecord`]'s count, depth and deadline limits, and
/// records the document's own Tika failures instead of failing the
/// container.
#[derive(Debug, Default, Clone, Copy)]
pub struct ParsingEmbeddedDocumentExtractor;

static INSTANCE: LazyLock<Arc<dyn EmbeddedDocumentExtractor>> =
    LazyLock::new(|| Arc::new(ParsingEmbeddedDocumentExtractor));

impl ParsingEmbeddedDocumentExtractor {
    /// `INSTANCE`, shared.
    pub fn instance() -> Arc<dyn EmbeddedDocumentExtractor> {
        Arc::clone(&INSTANCE)
    }

    /// `checkEmbeddedLimits(parseRecord, context)`: may another embedded
    /// document be parsed? In order: the task deadline, the count (a hard
    /// stop), the depth (of this document's children only). A reached
    /// limit is flagged in the record, and is `Err` when configured to
    /// throw, for every later sibling too.
    pub fn check_embedded_limits(
        &self,
        record: &ParseRecord,
        context: &ParseContext,
    ) -> Result<bool, TikaError> {
        let timeout = context.get::<ParseTimeout>();
        let deadline = || {
            TikaError::embedded_limit_reached(
                EmbeddedLimitType::Deadline,
                timeout.map_or(0, ParseTimeout::get_total_timeout_millis),
            )
        };
        if record.is_task_deadline_reached() {
            if record.is_throw_on_deadline() {
                return Err(deadline());
            }
            return Ok(false);
        }
        if timeout.is_some_and(|t| t.remaining_millis() <= 0) {
            record.set_task_deadline_reached(true);
            if record.is_throw_on_deadline() {
                return Err(deadline());
            }
            return Ok(false);
        }

        let max_count = record.get_max_embedded_count();
        let count_limit =
            || TikaError::embedded_limit_reached(EmbeddedLimitType::MaxCount, i64::from(max_count));
        if record.is_embedded_count_limit_reached() {
            if record.is_throw_on_max_count() {
                return Err(count_limit());
            }
            return Ok(false);
        }
        if max_count >= 0 && record.get_embedded_count() >= max_count {
            record.set_embedded_count_limit_reached(true);
            if record.is_throw_on_max_count() {
                return Err(count_limit());
            }
            return Ok(false);
        }

        // the child would be one level below the current document
        let max_depth = record.get_max_embedded_depth();
        if max_depth >= 0 && record.get_embedded_depth() + 1 > max_depth {
            record.set_embedded_depth_limit_reached(true);
            if record.is_throw_on_max_depth() {
                return Err(TikaError::embedded_limit_reached(
                    EmbeddedLimitType::MaxDepth,
                    i64::from(max_depth),
                ));
            }
            return Ok(false);
        }
        Ok(true)
    }

    /// `recordException(e, context)`: into the context's [`ParseRecord`],
    /// if any.
    pub fn record_exception(&self, e: TikaError, context: &ParseContext) {
        if let Some(record) = context.get::<ParseRecord>() {
            record.add_exception(e);
        }
    }

    /// `getDelegatingParser()`.
    pub fn get_delegating_parser(&self) -> DelegatingParser {
        DelegatingParser
    }

    /// `isWriteFileNameToContent(context)`: unless the context's
    /// [`SaxOutputConfig`] says otherwise.
    pub fn is_write_file_name_to_content(&self, context: &ParseContext) -> bool {
        context
            .get::<SaxOutputConfig>()
            .is_none_or(SaxOutputConfig::is_write_file_name_to_content)
    }

    /// The delegate parse and Java's `catch` clauses: `Ok(true)` for a
    /// clean parse, `Ok(false)` for a Tika failure recorded, `Err` to
    /// propagate (a corrupt file becomes an I/O error, to stop the
    /// container).
    fn parse_delegate(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<bool, TikaError> {
        let mut embedded = EmbeddedContentHandler::new(BodyContentHandler::new(handler));
        match DelegatingParser.parse(tis, &mut embedded, metadata, context) {
            Ok(()) => Ok(true),
            Err(e @ TikaError::CorruptedFile { .. }) => {
                Err(TikaError::Io(io::Error::other(IoCause(e))))
            }
            Err(e) if e.is_tika_exception() => {
                self.record_exception(e, context);
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }
}

impl EmbeddedDocumentExtractor for ParsingEmbeddedDocumentExtractor {
    /// The record's limits first, then the context's [`DocumentSelector`],
    /// then its [`FilenameFilter`] (on the resource name, if any).
    fn should_parse_embedded(
        &self,
        metadata: &Metadata,
        context: &ParseContext,
    ) -> Result<bool, TikaError> {
        if let Some(record) = context.get::<ParseRecord>()
            && !self.check_embedded_limits(record, context)?
        {
            return Ok(false);
        }
        if let Some(selector) = context.get::<Arc<dyn DocumentSelector>>() {
            return Ok(selector.select(metadata));
        }
        if let Some(filter) = context.get::<Arc<dyn FilenameFilter>>()
            && let Some(name) = metadata.get(&tika_core_properties::RESOURCE_NAME_KEY)
        {
            return Ok(filter.accept(Path::new(""), name));
        }
        Ok(true)
    }

    /// Charges the stream to the temp budget, enforces the limits (also
    /// for callers that skipped `should_parse_embedded`), counts the
    /// document, fills in a missing `Content-Length` the stream knows
    /// without spooling, then parses it close-shielded, nested one level
    /// deeper. With `output_html`, wraps it in a package-entry `<div>`
    /// (with an `<h1>` of the resource name, unless configured off) and
    /// closes whatever an aborted parse left open.
    fn parse_embedded(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
        output_html: bool,
    ) -> Result<(), TikaError> {
        TempLimits::apply(Some(tis), Some(context))?;
        let record = context.get::<ParseRecord>().cloned();
        if let Some(r) = &record {
            if !self.check_embedded_limits(r, context)? {
                return Ok(());
            }
            r.increment_embedded_count();
        }

        if metadata
            .get(&http_headers::CONTENT_LENGTH)
            .is_none_or(java_is_blank)
            && tis.has_length()
        {
            let length = tis.get_length()?;
            metadata.set(&http_headers::CONTENT_LENGTH, length.to_string().as_str());
        }

        if output_html {
            let mut attributes = Attributes::new();
            attributes.add_attribute("", "class", "class", "CDATA", "package-entry");
            handler.start_element(XHTML, "div", "div", &attributes)?;
        }
        let name = metadata
            .get(&tika_core_properties::RESOURCE_NAME_KEY)
            .map(str::to_string);
        if let Some(name) = name
            && self.is_write_file_name_to_content(context)
            && !name.is_empty()
            && output_html
        {
            handler.start_element(XHTML, "h1", "h1", &Attributes::new())?;
            handler.characters(&name)?;
            handler.end_element(XHTML, "h1", "h1")?;
        }

        if let Some(r) = &record {
            r.enter_embedded();
        }
        tis.set_close_shield();
        let result = if output_html {
            let mut balancer = XhtmlBalancingHandler::new(&mut *handler);
            let result = self.parse_delegate(tis, &mut balancer, metadata, context);
            // only an aborted parse can leave elements open
            if !matches!(result, Ok(true)) {
                // as a Java `finally`: a failure here replaces the parse's
                if let Err(e) = balancer.drain_open_elements() {
                    finish(&record, tis);
                    return Err(e);
                }
            }
            result
        } else {
            self.parse_delegate(tis, handler, metadata, context)
        };
        finish(&record, tis);
        if output_html {
            handler.end_element(XHTML, "div", "div")?;
        }
        result.map(|_| ())
    }
}

/// The `finally` bookkeeping: one level up, the shield off.
fn finish(record: &Option<ParseRecord>, tis: &mut TikaInputStream) {
    if let Some(r) = record {
        r.exit_embedded();
    }
    tis.remove_close_shield();
}
