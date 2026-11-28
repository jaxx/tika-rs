// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.extractor.EmbeddedMetadataLookup` and
//! `ParentMetadata`.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::metadata::Metadata;
use crate::sax::AbstractRecursiveParserWrapperHandler;

/// `EmbeddedMetadataLookup`: in the context during a
/// [`RecursiveParserWrapper`](crate::parser::RecursiveParserWrapper)
/// parse, the metadata kept so far for each embedded document.
#[derive(Debug, Clone)]
pub struct EmbeddedMetadataLookup {
    handler: Arc<dyn AbstractRecursiveParserWrapperHandler>,
}

impl EmbeddedMetadataLookup {
    pub fn new(handler: Arc<dyn AbstractRecursiveParserWrapperHandler>) -> Self {
        EmbeddedMetadataLookup { handler }
    }

    /// `kept(idPath)`: a copy of the metadata kept for the document with
    /// that `X-TIKA:embedded_id_path`, if it has finished.
    pub fn kept(&self, id_path: Option<&str>) -> Option<Metadata> {
        id_path.and_then(|p| self.handler.get_embedded_metadata(p))
    }

    /// Replaces the metadata kept for that document (Java writes on the
    /// kept object `kept` returns); whether one was kept.
    pub fn replace_kept(&self, id_path: &str, metadata: Metadata) -> bool {
        self.handler.replace_embedded_metadata(id_path, metadata)
    }
}

/// `ParentMetadata`: in the context while an embedded document is parsed,
/// the metadata of the document that contains it.
///
/// Java holds the parent's live object; this is a copy taken when the
/// parent's own parse began, so it lacks what the parent's parser has set
/// since. What Java writes to the live parent mid-parse is
/// [queued](Self::queue_write); clones share the queue, and the owner of
/// the parent's metadata [applies](Self::apply_writes) it.
#[derive(Clone)]
pub struct ParentMetadata {
    metadata: Metadata,
    writes: Arc<Mutex<Vec<ParentWrite>>>,
}

type ParentWrite = Box<dyn FnOnce(&mut Metadata) + Send>;

impl fmt::Debug for ParentMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParentMetadata")
            .field("metadata", &self.metadata)
            .field("queued_writes", &self.writes().len())
            .finish()
    }
}

impl ParentMetadata {
    pub fn new(metadata: Metadata) -> Self {
        ParentMetadata {
            metadata,
            writes: Arc::default(),
        }
    }

    /// `getMetadata()`.
    pub fn get_metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn writes(&self) -> MutexGuard<'_, Vec<ParentWrite>> {
        self.writes.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A write Java makes to `getMetadata()`, for the owner to apply.
    pub fn queue_write(&self, write: impl FnOnce(&mut Metadata) + Send + 'static) {
        self.writes().push(Box::new(write));
    }

    /// Applies, in order, and forgets the queued writes.
    pub fn apply_writes(&self, metadata: &mut Metadata) {
        let writes = std::mem::take(&mut *self.writes());
        for write in writes {
            write(metadata);
        }
    }
}
