// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.InferenceUnit`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use super::InputKind;
use crate::metadata::{Metadata, tika_core_properties};
use crate::mime::MediaType;

/// A document's metadata as an inference unit holds it: shared, so the
/// units of one document (and the dispatcher, which writes it back) see
/// one object, as Java's units share the live `Metadata`.
pub type SharedMetadata = Arc<Mutex<Metadata>>;

/// A new [`SharedMetadata`] holding `metadata`.
pub fn shared(metadata: Metadata) -> SharedMetadata {
    Arc::new(Mutex::new(metadata))
}

/// Locks a [`SharedMetadata`], past a poisoned lock.
pub fn lock(metadata: &SharedMetadata) -> MutexGuard<'_, Metadata> {
    metadata.lock().unwrap_or_else(|e| e.into_inner())
}

/// `INLINE` and `RENDERING`: their results belong on their parent.
const LIFTED: [&str; 2] = ["INLINE", "RENDERING"];

/// `InferenceUnit`: one thing offered to the dispatcher (the bytes of an
/// image, a page render, a media clip, or a document's text) with the
/// document it came from and, when known, its parent. A task writes its
/// results on the [destination](Self::get_destination), which the
/// dispatcher decides.
#[derive(Debug, Clone)]
pub struct InferenceUnit {
    kind: InputKind,
    type_: Option<MediaType>,
    target: SharedMetadata,
    parent: Option<SharedMetadata>,
    destination: SharedMetadata,
    target_id_path: Option<String>,
    parent_id_path: Option<String>,
    path: Option<PathBuf>,
    text: Option<String>,
    size: i64,
    page: i32,
}

fn id_path(metadata: &SharedMetadata) -> Option<String> {
    lock(metadata)
        .get(&tika_core_properties::EMBEDDED_ID_PATH)
        .map(str::to_string)
}

impl InferenceUnit {
    /// `new InferenceUnit(kind, type, target, parent, path)`: the id paths
    /// from the documents' `X-TIKA:embedded_id_path`. Fails if the file's
    /// size cannot be read.
    pub fn new(
        kind: InputKind,
        type_: MediaType,
        target: SharedMetadata,
        parent: Option<SharedMetadata>,
        path: &Path,
    ) -> io::Result<Self> {
        Self::with_page(kind, type_, target, parent, path, -1)
    }

    /// `new InferenceUnit(kind, type, target, parent, path, page)`: a unit
    /// that is one page of its target; `page` is 1-based.
    pub fn with_page(
        kind: InputKind,
        type_: MediaType,
        target: SharedMetadata,
        parent: Option<SharedMetadata>,
        path: &Path,
        page: i32,
    ) -> io::Result<Self> {
        let target_id_path = id_path(&target);
        let parent_id_path = parent.as_ref().and_then(id_path);
        Self::with_id_paths(
            kind,
            type_,
            target,
            parent,
            target_id_path,
            parent_id_path,
            path,
            page,
        )
    }

    /// As [`with_page`](Self::with_page), with id paths the dispatcher
    /// resolved for documents the wrapper did not number.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn with_id_paths(
        kind: InputKind,
        type_: MediaType,
        target: SharedMetadata,
        parent: Option<SharedMetadata>,
        target_id_path: Option<String>,
        parent_id_path: Option<String>,
        path: &Path,
        page: i32,
    ) -> io::Result<Self> {
        let size = fs::metadata(path)?.len() as i64;
        let destination = placed(&target, parent.as_ref(), target_id_path.as_deref());
        Ok(InferenceUnit {
            kind,
            type_: Some(type_),
            target,
            parent,
            destination,
            target_id_path,
            parent_id_path,
            path: Some(path.to_path_buf()),
            text: None,
            size,
            page,
        })
    }

    /// `new InferenceUnit(type, target, parent, text)`: a `TEXT` unit, the
    /// target's extracted text held in memory; results go on the target.
    /// `type_` is `None` where Java's is `null` (no parsable type).
    pub fn for_text(
        type_: Option<MediaType>,
        target: SharedMetadata,
        parent: Option<SharedMetadata>,
        text: &str,
    ) -> Self {
        let target_id_path = id_path(&target);
        let parent_id_path = parent.as_ref().and_then(id_path);
        InferenceUnit {
            kind: InputKind::Text,
            type_,
            destination: target.clone(),
            target,
            parent,
            target_id_path,
            parent_id_path,
            path: None,
            text: Some(text.to_string()),
            size: text.len() as i64,
            page: -1,
        }
    }

    /// `aimed(target, parent, destination)`: the same unit aimed at the
    /// metadata still read.
    pub(crate) fn aimed(
        &self,
        target: SharedMetadata,
        parent: Option<SharedMetadata>,
        destination: SharedMetadata,
    ) -> Self {
        InferenceUnit {
            target,
            parent,
            destination,
            ..self.clone()
        }
    }

    /// `lifts(target)`: whether results for this document belong on the
    /// one it is part of (an inline part or a page render).
    pub fn lifts(target: &Metadata) -> bool {
        target
            .get(&tika_core_properties::EMBEDDED_RESOURCE_TYPE)
            .is_some_and(|t| LIFTED.contains(&t))
    }

    /// `getDestination()`: where a task writes this unit's results.
    pub fn get_destination(&self) -> &SharedMetadata {
        &self.destination
    }

    /// `isLifted()`: whether the results go on another document than the
    /// target.
    pub fn is_lifted(&self) -> bool {
        !Arc::ptr_eq(&self.destination, &self.target)
    }

    /// `getText()`: a `TEXT` unit's text; `None` for the rest.
    pub fn get_text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// `getPage()`: the 1-based page this unit renders, for `PAGES`; -1
    /// otherwise.
    pub fn get_page(&self) -> i32 {
        self.page
    }

    pub fn get_kind(&self) -> InputKind {
        self.kind
    }

    pub fn get_type(&self) -> Option<&MediaType> {
        self.type_.as_ref()
    }

    /// `getTarget()`: the document the bytes belong to.
    pub fn get_target(&self) -> &SharedMetadata {
        &self.target
    }

    /// `getParent()`: the document the target is embedded in; `None` at
    /// the top level.
    pub fn get_parent(&self) -> Option<&SharedMetadata> {
        self.parent.as_ref()
    }

    pub fn get_target_id_path(&self) -> Option<&str> {
        self.target_id_path.as_deref()
    }

    pub fn get_parent_id_path(&self) -> Option<&str> {
        self.parent_id_path.as_deref()
    }

    pub fn get_path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// `getSize()`: the file's size, or the text's UTF-8 length.
    pub fn get_size(&self) -> i64 {
        self.size
    }

    /// `getBytes()`: readable during a task run only; the file is deleted
    /// when the flush ends.
    pub fn get_bytes(&self) -> io::Result<Vec<u8>> {
        match (&self.text, &self.path) {
            (Some(text), _) => Ok(text.as_bytes().to_vec()),
            (None, Some(path)) => fs::read(path),
            (None, None) => Ok(Vec::new()),
        }
    }
}

/// `placed(target, parent, targetIdPath)`: the parent for an inline part
/// or a page render that has one, the target otherwise.
pub(crate) fn placed(
    target: &SharedMetadata,
    parent: Option<&SharedMetadata>,
    target_id_path: Option<&str>,
) -> SharedMetadata {
    match parent {
        Some(p) if target_id_path.is_some() && InferenceUnit::lifts(&lock(target)) => p.clone(),
        _ => target.clone(),
    }
}
