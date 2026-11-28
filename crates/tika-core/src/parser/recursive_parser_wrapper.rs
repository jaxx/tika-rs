// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.RecursiveParserWrapper`.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use crate::config::OutputLimits;
use crate::error::{IgnoreZeroByteFile, TikaError, is_write_limit_reached};
use crate::extractor::embedded_document_util::{self, EmbeddedResourcePrefix};
use crate::extractor::{EmbeddedMetadataLookup, ParentMetadata};
use crate::io::filename_utils;
use crate::io::{StreamGauge, TikaInputStream};
use crate::java::java_len;
use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::mime::MediaType;
use crate::parser::{ParseContext, ParseRecord, Parser};

use crate::sax::{
    AbstractRecursiveParserWrapperHandler, Attributes, ContentHandler, SaxResult,
    SecureContentHandler, utf16_prefix,
};
use crate::utils::{exception_utils, parser_utils};

/// Parses a document and, through the context's parser, every document
/// embedded in it, reporting each one, with its own handler and metadata,
/// to an [`AbstractRecursiveParserWrapperHandler`] (usually a
/// [`RecursiveParserWrapperHandler`](crate::sax::RecursiveParserWrapperHandler),
/// which keeps them as a list).
///
/// An embedded document's failure is recorded in its metadata (unless
/// `catch_embedded_exceptions` is off); the container's is recorded as
/// `X-TIKA:EXCEPTION:container_exception` and returned. The factory's
/// write limit, and the zip-bomb ratio, apply to the whole tree.
#[derive(Clone)]
pub struct RecursiveParserWrapper {
    parser: Arc<dyn Parser>,
    catch_embedded_exceptions: bool,
}

impl fmt::Debug for RecursiveParserWrapper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecursiveParserWrapper")
            .field("parser", &self.parser.class_name())
            .field("catch_embedded_exceptions", &self.catch_embedded_exceptions)
            .finish()
    }
}

impl RecursiveParserWrapper {
    /// `context.get(RecursivelySecureContentHandler.class) != null`: a
    /// wrapper's secure handler is in the context (the wrapper is parsing).
    pub(crate) fn is_secure_handler_in(context: &ParseContext) -> bool {
        context.get::<SecureState>().is_some()
    }

    /// `new RecursiveParserWrapper(wrappedParser)`: embedded failures are
    /// recorded, not returned.
    pub fn new(parser: Arc<dyn Parser>) -> Self {
        Self::with_catch_embedded_exceptions(parser, true)
    }

    /// `new RecursiveParserWrapper(wrappedParser, catchEmbeddedExceptions)`.
    pub fn with_catch_embedded_exceptions(parser: Arc<dyn Parser>, catch: bool) -> Self {
        RecursiveParserWrapper {
            parser,
            catch_embedded_exceptions: catch,
        }
    }

    /// `getResourceName(metadata, counter)`: the document's name from its
    /// resource name, internal path, relationship id or version number,
    /// else `embedded-<n>` plus an extension from its type (flagged as
    /// inferred); without any directory part.
    pub fn get_resource_name(metadata: &mut Metadata, counter: &AtomicI32) -> String {
        let name = if let Some(n) = metadata.get(&tika_core_properties::RESOURCE_NAME_KEY) {
            n.to_string()
        } else if let Some(p) = metadata.get(&tika_core_properties::INTERNAL_PATH) {
            filename_utils::get_name(p).to_string()
        } else if let Some(id) = metadata.get(&tika_core_properties::EMBEDDED_RELATIONSHIP_ID) {
            id.to_string()
        } else if let Some(v) = metadata.get(&tika_core_properties::VERSION_NUMBER) {
            format!("version-number-{v}")
        } else {
            let n = counter.fetch_add(1, Ordering::Relaxed) + 1;
            let name = embedded_document_util::generate_resource_name(
                EmbeddedResourcePrefix::Embedded,
                n,
                metadata.get(&http_headers::CONTENT_TYPE),
            );
            metadata.set_bool(
                &tika_core_properties::RESOURCE_NAME_EXTENSION_INFERRED,
                true,
            );
            name
        };
        // parsers may give paths, not just names
        filename_utils::get_name(&name).to_string()
    }

    /// [`parse`](Parser::parse) with the shared handler itself.
    pub fn parse_with(
        &self,
        tis: &mut TikaInputStream,
        handler: Arc<dyn AbstractRecursiveParserWrapperHandler>,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let state = Arc::new(ParserState {
            handler: Arc::clone(&handler),
            unknown_count: AtomicI32::new(0),
            embedded_count: AtomicI32::new(0),
        });
        let parent = ParentMetadata::new(metadata.clone());
        let decorator = EmbeddedParserDecorator {
            parser: Arc::clone(&self.parser),
            location: "/".to_string(),
            embedded_id_path: "/".to_string(),
            state,
            parent_metadata: parent.clone(),
            catch_embedded_exceptions: self.catch_embedded_exceptions,
        };
        // as Java, left in the context after the parse
        context.set::<Arc<dyn Parser>>(Some(Arc::new(decorator)));
        let pre_parse_lookup = context.get::<EmbeddedMetadataLookup>().cloned();
        context.set(Some(EmbeddedMetadataLookup::new(Arc::clone(&handler))));
        let mut local = handler.create_handler(Some(context));
        let started = Instant::now();
        handler.start_document()?;

        let (write_limit, throw_on_write_limit_reached) = handler
            .get_content_handler_factory()
            .as_write_limiter()
            .map_or((-1, true), |w| {
                (w.get_write_limit(), w.is_throw_on_write_limit_reached())
            });
        let secure_state = SecureState {
            counter: Arc::new(Mutex::new(SecureHandlerCounter::new(
                write_limit,
                tis.gauge(),
            ))),
            throw_on_write_limit_reached,
        };
        let result = {
            let mut secure = RecursivelySecureContentHandler::new(
                &mut local,
                tis,
                secure_state.clone(),
                context,
            );
            context.set(Some(secure_state.clone()));
            self.parser.parse(tis, &mut secure, metadata, context)
        };
        // what the embedded documents wrote to their (live, in Java) parent
        parent.apply_writes(metadata);
        let result = match result {
            Ok(()) => Ok(()),
            Err(e) => {
                if matches!(e, TikaError::EncryptedDocument { .. }) {
                    metadata.set(&tika_core_properties::IS_ENCRYPTED, "true");
                }
                if is_write_limit_reached(&e) {
                    metadata.set(&tika_core_properties::WRITE_LIMIT_REACHED, "true");
                    Ok(())
                } else {
                    metadata.add(
                        &tika_core_properties::CONTAINER_EXCEPTION,
                        exception_utils::format(&e, Some(context)).as_str(),
                    );
                    if secure_state.lock().zip_bomb_detected {
                        Err(TikaError::tika("Zip bomb detected!").with_source(e))
                    } else {
                        Err(e)
                    }
                }
            }
        };

        // finally
        metadata.set(
            &tika_core_properties::PARSE_TIME_MILLIS,
            started.elapsed().as_millis().to_string().as_str(),
        );
        handler.end_document_with(&mut *local, metadata)?;
        handler.end_document()?;
        context.set::<SecureState>(None);
        context.set(pre_parse_lookup);
        result
    }
}

impl Parser for RecursiveParserWrapper {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.parser.get_supported_types(context)
    }

    /// The handler must be an [`AbstractRecursiveParserWrapperHandler`]
    /// (`ContentHandler::as_recursive_parser_wrapper_handler`); Java's
    /// `IllegalStateException` otherwise is a panic.
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let Some(handler) = handler.as_recursive_parser_wrapper_handler() else {
            panic!("ContentHandler must implement RecursiveParserWrapperHandler");
        };
        self.parse_with(tis, handler, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.RecursiveParserWrapper"
    }

    fn wrapped_parser(&self) -> Option<Arc<dyn Parser>> {
        Some(Arc::clone(&self.parser))
    }
}

/// `ParserState`: per call to `parse`, shared by every level.
#[derive(Debug)]
struct ParserState {
    handler: Arc<dyn AbstractRecursiveParserWrapperHandler>,
    unknown_count: AtomicI32,
    /// effectively 1-indexed
    embedded_count: AtomicI32,
}

/// `EmbeddedParserDecorator`: the context's parser during the parse. Each
/// embedded document gets its own handler and is reported to the shared
/// handler; its children are parsed by a decorator one level down.
struct EmbeddedParserDecorator {
    parser: Arc<dyn Parser>,
    location: String,
    embedded_id_path: String,
    state: Arc<ParserState>,
    /// the document whose embedded documents this decorator parses; its
    /// owner applies the writes queued on it
    parent_metadata: ParentMetadata,
    catch_embedded_exceptions: bool,
}

impl EmbeddedParserDecorator {
    fn new(
        parser: Arc<dyn Parser>,
        mut location: String,
        embedded_id_path: String,
        state: Arc<ParserState>,
        parent_metadata: ParentMetadata,
        catch_embedded_exceptions: bool,
    ) -> Self {
        if !location.ends_with('/') {
            location.push('/');
        }
        EmbeddedParserDecorator {
            parser,
            location,
            embedded_id_path,
            state,
            parent_metadata,
            catch_embedded_exceptions,
        }
    }

    /// Java's `catch` clauses, in order: SAX (write limit and zip bomb
    /// propagate), corrupt file (propagates), other Tika (recorded).
    fn handle_failure(
        &self,
        e: TikaError,
        secure: &SecureState,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> Result<(), TikaError> {
        if e.is_sax_exception() {
            if is_write_limit_reached(&e) {
                metadata.add(&tika_core_properties::WRITE_LIMIT_REACHED, "true");
                return Err(e);
            }
            if secure.lock().zip_bomb_detected {
                return Err(e);
            }
            if self.catch_embedded_exceptions {
                parser_utils::record_parser_failure(self, &e, metadata, Some(context));
                return Ok(());
            }
            return Err(e);
        }
        if matches!(e, TikaError::CorruptedFile { .. }) {
            return Err(e);
        }
        if e.is_tika_exception() {
            if matches!(e, TikaError::EncryptedDocument { .. }) {
                metadata.set_bool(&tika_core_properties::IS_ENCRYPTED, true);
            }
            if context.get::<IgnoreZeroByteFile>().is_some()
                && matches!(e, TikaError::ZeroByteFile { .. })
            {
                return Ok(());
            }
            if self.catch_embedded_exceptions {
                parser_utils::record_parser_failure(self, &e, metadata, Some(context));
                return Ok(());
            }
        }
        Err(e)
    }
}

impl Parser for EmbeddedParserDecorator {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.parser.get_supported_types(context)
    }

    /// The handler passed in is ignored: the document gets a fresh one.
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        _ignore: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let state = &self.state;
        let object_name = RecursiveParserWrapper::get_resource_name(metadata, &state.unknown_count);
        let object_location = format!("{}{object_name}", self.location);
        metadata.add(
            &tika_core_properties::EMBEDDED_RESOURCE_PATH,
            object_location.as_str(),
        );

        let count = state.embedded_count.fetch_add(1, Ordering::Relaxed) + 1;
        let id_path = if self.embedded_id_path == "/" {
            format!("/{count}")
        } else {
            format!("{}/{count}", self.embedded_id_path)
        };
        metadata.add(&tika_core_properties::EMBEDDED_ID_PATH, id_path.as_str());
        metadata.set_int(&tika_core_properties::EMBEDDED_ID, count);
        let mut local = state.handler.create_handler(Some(context));
        state
            .handler
            .start_embedded_document(&mut *local, metadata)?;

        let pre_context_parser = context.get::<Arc<dyn Parser>>().cloned();
        let parent = ParentMetadata::new(metadata.clone());
        context.set::<Arc<dyn Parser>>(Some(Arc::new(EmbeddedParserDecorator::new(
            Arc::clone(&self.parser),
            object_location,
            id_path,
            Arc::clone(state),
            parent.clone(),
            self.catch_embedded_exceptions,
        ))));
        let started = Instant::now();
        // the parent's state, restored at the end of this parse
        let pre_parse_secure = context
            .get::<SecureState>()
            .cloned()
            .expect("an embedded parse outside RecursiveParserWrapper.parse");
        let pre_parse_parent_metadata = context.get::<ParentMetadata>().cloned();
        context.set(Some(self.parent_metadata.clone()));

        tis.set_close_shield();
        let result = {
            let mut secure = RecursivelySecureContentHandler::new(
                &mut local,
                tis,
                pre_parse_secure.clone(),
                context,
            );
            context.set(Some(pre_parse_secure.clone()));
            self.parser.parse(tis, &mut secure, metadata, context)
        };
        parent.apply_writes(metadata);
        let result = match result {
            Ok(()) => Ok(()),
            Err(e) => self.handle_failure(e, &pre_parse_secure, metadata, context),
        };

        // finally
        tis.remove_close_shield();
        context.set(pre_context_parser);
        context.set(Some(pre_parse_secure));
        context.set(pre_parse_parent_metadata);
        metadata.set(
            &tika_core_properties::PARSE_TIME_MILLIS,
            started.elapsed().as_millis().to_string().as_str(),
        );
        state.handler.end_embedded_document(&mut *local, metadata)?;
        result
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.RecursiveParserWrapper$EmbeddedParserDecorator"
    }

    fn wrapped_parser(&self) -> Option<Arc<dyn Parser>> {
        Some(Arc::clone(&self.parser))
    }

    fn is_stateful(&self) -> bool {
        true
    }
}

/// `SecureHandlerCounter`: the budget shared by every level's handler.
#[derive(Debug)]
struct SecureHandlerCounter {
    total_write_limit: i32,
    write_limit_reached: bool,
    /// total chars written to all handlers
    total_chars: i32,
    /// the container's stream: the denominator of the ratio across the tree
    root_stream: StreamGauge,
    /// total chars produced by all handlers, written or not
    ratio_chars: i64,
    zip_bomb_detected: bool,
}

impl SecureHandlerCounter {
    fn new(total_write_limit: i32, root_stream: StreamGauge) -> Self {
        SecureHandlerCounter {
            total_write_limit,
            write_limit_reached: false,
            total_chars: 0,
            root_stream,
            ratio_chars: 0,
            zip_bomb_detected: false,
        }
    }

    /// `getAvailable(length)`.
    fn get_available(&self, length: i32) -> i32 {
        (self.total_write_limit - self.total_chars).min(length)
    }
}

/// What Java keeps in the context as the current
/// `RecursivelySecureContentHandler`: the parts a child's handler takes
/// from its parent's.
#[derive(Debug, Clone)]
struct SecureState {
    counter: Arc<Mutex<SecureHandlerCounter>>,
    throw_on_write_limit_reached: bool,
}

impl SecureState {
    fn lock(&self) -> MutexGuard<'_, SecureHandlerCounter> {
        self.counter.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// `RecursivelySecureContentHandler`: a [`SecureContentHandler`] whose
/// element events skip the depth checks, whose text counts against the
/// tree's shared write limit, and whose ratio is also checked for the
/// whole tree against the container's stream.
struct RecursivelySecureContentHandler<'a> {
    inner: SecureContentHandler<'a>,
    state: SecureState,
    record: Option<ParseRecord>,
}

impl<'a> RecursivelySecureContentHandler<'a> {
    fn new(
        handler: impl ContentHandler + 'a,
        tis: &TikaInputStream,
        state: SecureState,
        context: &ParseContext,
    ) -> Self {
        let mut inner = SecureContentHandler::new(handler, tis);
        let limits = OutputLimits::get(Some(context));
        inner.set_output_threshold(limits.get_zip_bomb_threshold());
        inner.set_maximum_compression_ratio(limits.get_zip_bomb_ratio());
        RecursivelySecureContentHandler {
            inner,
            state,
            record: context.get::<ParseRecord>().cloned(),
        }
    }

    /// `advance(length)`: this handler's ratio, then the tree's.
    fn advance(&mut self, length: i64) -> SaxResult {
        self.inner.advance(length)?;
        let mut counter = self.state.lock();
        counter.ratio_chars += length;
        let result = self
            .inner
            .check_compression_ratio(counter.ratio_chars, &counter.root_stream);
        if result.is_err() {
            counter.zip_bomb_detected = true;
        }
        result
    }

    /// `SecureContentHandler.characters`/`ignorableWhitespace` with this
    /// handler's `advance`.
    fn secure_text(&mut self, ch: &str, whitespace: bool) -> SaxResult {
        self.advance(java_len(ch) as i64)?;
        let handler = self.inner.handler_mut();
        let result = if whitespace {
            handler.ignorable_whitespace(ch)
        } else {
            handler.characters(ch)
        };
        match result {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    /// The write limit applied to `ch`.
    fn limited_text(&mut self, ch: &str, whitespace: bool) -> SaxResult {
        let (reached, limit) = {
            let c = self.state.lock();
            (c.write_limit_reached, c.total_write_limit)
        };
        if reached {
            return Ok(());
        }
        if limit < 0 {
            return self.secure_text(ch, whitespace);
        }
        let length = java_len(ch) as i32;
        let available = self.state.lock().get_available(length);
        self.secure_text(utf16_prefix(ch, available.max(0) as usize), whitespace)?;
        self.state.lock().total_chars += available;
        if available < length {
            return self.handle_write_limit_reached();
        }
        Ok(())
    }

    /// `handleWriteLimitReached()`.
    fn handle_write_limit_reached(&mut self) -> SaxResult {
        let limit = {
            let mut c = self.state.lock();
            c.write_limit_reached = true;
            c.total_write_limit
        };
        if self.state.throw_on_write_limit_reached {
            return Err(TikaError::write_limit_reached(limit));
        }
        if let Some(record) = &self.record {
            record.set_write_limit_reached(true);
        }
        Ok(())
    }
}

impl ContentHandler for RecursivelySecureContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(self.inner.handler_mut())
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(self.inner.handler_ref())
    }

    /// Straight to the handler: no depth checks.
    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        self.inner
            .handler_mut()
            .start_element(uri, local_name, name, atts)
    }

    /// Straight to the handler.
    fn end_element(&mut self, uri: &str, local_name: &str, name: &str) -> SaxResult {
        self.inner.handler_mut().end_element(uri, local_name, name)
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        self.limited_text(ch, false)
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.limited_text(ch, true)
    }
}
