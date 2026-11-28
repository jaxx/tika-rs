// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.sax.AbstractRecursiveParserWrapperHandler`
//! and `RecursiveParserWrapperHandler`.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::error::TikaError;
use crate::java::java_is_blank;
use crate::metadata::{Metadata, tika_core_properties};
use crate::parser::{ParseContext, RecursiveParserWrapper};
use crate::sax::{ContentHandler, ContentHandlerFactory, SaxResult};

const MAX_DEPTH: i32 = 100;

/// The state every `AbstractRecursiveParserWrapperHandler` has: its
/// factory and the current embedded depth.
#[derive(Debug)]
pub struct RecursiveHandlerBase {
    factory: Arc<dyn ContentHandlerFactory>,
    embedded_depth: AtomicI32,
}

impl RecursiveHandlerBase {
    pub fn new(factory: Arc<dyn ContentHandlerFactory>) -> Self {
        RecursiveHandlerBase {
            factory,
            embedded_depth: AtomicI32::new(0),
        }
    }
}

/// `AbstractRecursiveParserWrapperHandler`: receives one handler and one
/// metadata per document from a [`RecursiveParserWrapper`].
///
/// Shared (`Arc<dyn …>`) between the wrapper and the parsers it installs
/// for embedded documents, so its methods take `&self`; an implementation
/// keeps its state behind a lock. The defaults are the abstract class's
/// behaviour; [`base`](Self::base) holds its fields.
pub trait AbstractRecursiveParserWrapperHandler: fmt::Debug + Send + Sync {
    /// The abstract class's fields.
    fn base(&self) -> &RecursiveHandlerBase;

    /// `createHandler()`: a fresh handler from the factory.
    fn create_handler(&self, context: Option<&ParseContext>) -> Box<dyn ContentHandler> {
        self.base().factory.create_handler(context)
    }

    /// `startEmbeddedDocument(handler, metadata)`: one level deeper, as
    /// `X-TIKA:embedded_depth`; fails at depth 100.
    fn start_embedded_document(
        &self,
        _handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
    ) -> SaxResult {
        let depth = self.base().embedded_depth.fetch_add(1, Ordering::Relaxed) + 1;
        if depth >= MAX_DEPTH {
            return Err(TikaError::sax(format!(
                "Max embedded depth reached: {depth}"
            )));
        }
        metadata.set_int(&tika_core_properties::EMBEDDED_DEPTH, depth);
        Ok(())
    }

    /// `endEmbeddedDocument(handler, metadata)`.
    fn end_embedded_document(
        &self,
        _handler: &mut dyn ContentHandler,
        _metadata: &mut Metadata,
    ) -> SaxResult {
        self.decrement_embedded_depth();
        Ok(())
    }

    /// `decrementEmbeddedDepth()`.
    fn decrement_embedded_depth(&self) {
        self.base().embedded_depth.fetch_sub(1, Ordering::Relaxed);
    }

    /// `startDocument()` (the SAX event; a no-op).
    fn start_document(&self) -> SaxResult {
        Ok(())
    }

    /// `endDocument()` (the SAX event; a no-op).
    fn end_document(&self) -> SaxResult {
        Ok(())
    }

    /// `endDocument(handler, metadata)`: the container is done; depth 0.
    fn end_document_with(
        &self,
        _handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
    ) -> SaxResult {
        metadata.set_int(&tika_core_properties::EMBEDDED_DEPTH, 0);
        Ok(())
    }

    /// `getEmbeddedMetadata(idPath)`: a copy of the kept metadata of that
    /// document (Java returns the kept object itself).
    fn get_embedded_metadata(&self, _id_path: &str) -> Option<Metadata> {
        None
    }

    /// Replaces the kept metadata of that document, Java's writes on the
    /// object [`get_embedded_metadata`](Self::get_embedded_metadata)
    /// returns; whether one was kept. Nothing by default.
    fn replace_embedded_metadata(&self, _id_path: &str, _metadata: Metadata) -> bool {
        false
    }

    /// `getContentHandlerFactory()`.
    fn get_content_handler_factory(&self) -> &Arc<dyn ContentHandlerFactory> {
        &self.base().factory
    }
}

#[derive(Debug)]
struct Inner {
    base: RecursiveHandlerBase,
    metadata_list: Mutex<Vec<Metadata>>,
}

/// `RecursiveParserWrapperHandler`: keeps each document's metadata (with
/// its content as `X-TIKA:content`), the container first, then the
/// embedded documents in the order they finish.
///
/// A `Clone` handle on shared state; pass it to
/// [`RecursiveParserWrapper`] as the content handler, then read
/// [`get_metadata_list`](Self::get_metadata_list).
#[derive(Debug, Clone)]
pub struct RecursiveParserWrapperHandler(Arc<Inner>);

impl RecursiveParserWrapperHandler {
    pub fn new(factory: Arc<dyn ContentHandlerFactory>) -> Self {
        RecursiveParserWrapperHandler(Arc::new(Inner {
            base: RecursiveHandlerBase::new(factory),
            metadata_list: Mutex::new(Vec::new()),
        }))
    }

    fn list(&self) -> MutexGuard<'_, Vec<Metadata>> {
        self.0
            .metadata_list
            .lock()
            .unwrap_or_else(|p| p.into_inner())
    }

    /// `getMetadataList()`: a copy.
    pub fn get_metadata_list(&self) -> Vec<Metadata> {
        self.list().clone()
    }

    /// `addContent(handler, metadata)`: the handler's output, unless blank.
    fn add_content(&self, handler: &dyn ContentHandler, metadata: &mut Metadata) {
        let content = handler.as_string();
        if !java_is_blank(&content) {
            metadata.add(&tika_core_properties::TIKA_CONTENT, content.as_str());
            metadata.set(
                &tika_core_properties::TIKA_CONTENT_HANDLER_TYPE,
                self.0.base.factory.handler_type_name().as_str(),
            );
        }
    }

    /// `writeFinalEmbeddedPaths()`: some names are only known after their
    /// attachments are parsed, so the final paths are rebuilt from the id
    /// paths at the end.
    fn write_final_embedded_paths(list: &mut [Metadata]) {
        let mut id_to_name = HashMap::new();
        let unknown_count = AtomicI32::new(0);
        for metadata in list.iter_mut() {
            let Some(id) = metadata
                .get(&tika_core_properties::EMBEDDED_ID)
                .map(str::to_string)
            else {
                continue;
            };
            let name = RecursiveParserWrapper::get_resource_name(metadata, &unknown_count);
            id_to_name.insert(id, name);
        }
        for metadata in list.iter_mut() {
            let Some(id_path) = metadata.get(&tika_core_properties::EMBEDDED_ID_PATH) else {
                continue;
            };
            let id_path = id_path.strip_prefix('/').unwrap_or(id_path);
            let mut path = String::new();
            for id in java_split_slash(id_path) {
                path.push('/');
                // Java string concatenation of a missing name
                path.push_str(id_to_name.get(id).map_or("null", String::as_str));
            }
            metadata.set(
                &tika_core_properties::FINAL_EMBEDDED_RESOURCE_PATH,
                path.as_str(),
            );
        }
    }
}

/// Java `s.split("/")`: trailing empty pieces dropped (an empty string
/// gives one empty piece).
fn java_split_slash(s: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = s.split('/').collect();
    if s.is_empty() {
        return parts;
    }
    while parts.last() == Some(&"") {
        parts.pop();
    }
    parts
}

impl AbstractRecursiveParserWrapperHandler for RecursiveParserWrapperHandler {
    fn base(&self) -> &RecursiveHandlerBase {
        &self.0.base
    }

    fn end_embedded_document(
        &self,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
    ) -> SaxResult {
        self.decrement_embedded_depth();
        self.add_content(handler, metadata);
        if !metadata.is_empty() {
            self.list().push(metadata.clone());
        }
        Ok(())
    }

    fn end_document_with(
        &self,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
    ) -> SaxResult {
        metadata.set_int(&tika_core_properties::EMBEDDED_DEPTH, 0);
        self.add_content(handler, metadata);
        let mut list = self.list();
        if !metadata.is_empty() {
            list.insert(0, metadata.clone());
        }
        Self::write_final_embedded_paths(&mut list);
        Ok(())
    }

    fn get_embedded_metadata(&self, id_path: &str) -> Option<Metadata> {
        self.list()
            .iter()
            .find(|m| m.get(&tika_core_properties::EMBEDDED_ID_PATH) == Some(id_path))
            .cloned()
    }

    fn replace_embedded_metadata(&self, id_path: &str, metadata: Metadata) -> bool {
        let mut list = self.list();
        match list
            .iter_mut()
            .find(|m| m.get(&tika_core_properties::EMBEDDED_ID_PATH) == Some(id_path))
        {
            Some(kept) => {
                *kept = metadata;
                true
            }
            None => false,
        }
    }
}

/// A `DefaultHandler` to SAX (Java's handler extends it); what a
/// [`RecursiveParserWrapper`] is handed.
impl ContentHandler for RecursiveParserWrapperHandler {
    fn as_recursive_parser_wrapper_handler(
        &self,
    ) -> Option<Arc<dyn AbstractRecursiveParserWrapperHandler>> {
        Some(Arc::new(self.clone()))
    }
}
