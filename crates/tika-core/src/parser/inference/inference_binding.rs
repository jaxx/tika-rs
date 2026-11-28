// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.InferenceBinding`.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use super::{InputKind, Modality, TextChunker};
use crate::metadata::{Metadata, tiff};
use crate::mime::MediaType;
use crate::parser::enricher::content_enrichers::MIN_PIXELS;

/// `DEFAULT_MIN_PIXELS`: below this, in either dimension, an image is a
/// spacer, not a picture.
pub const DEFAULT_MIN_PIXELS: i32 = MIN_PIXELS;

/// `InferenceBinding`: one entry of the `"inference"` list: engine,
/// input, tasks, filters, budget.
#[derive(Clone)]
pub struct InferenceBinding {
    id: String,
    engine: String,
    input: InputKind,
    tasks: Vec<String>,
    include: BTreeSet<MediaType>,
    exclude: BTreeSet<MediaType>,
    max_chunks: i32,
    max_bytes: i64,
    enabled: bool,
    chunker: Option<Arc<dyn TextChunker>>,
    min_width: i32,
    min_height: i32,
    modality: Option<Modality>,
}

impl fmt::Debug for InferenceBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InferenceBinding")
            .field("id", &self.id)
            .field("engine", &self.engine)
            .field("input", &self.input)
            .field("tasks", &self.tasks)
            .finish_non_exhaustive()
    }
}

/// `InferenceBinding.Builder`.
#[derive(Clone)]
pub struct Builder {
    id: String,
    engine: String,
    input: InputKind,
    tasks: Vec<String>,
    include: Option<BTreeSet<MediaType>>,
    exclude: Option<BTreeSet<MediaType>>,
    max_chunks: i32,
    max_bytes: i64,
    enabled: bool,
    chunker: Option<Arc<dyn TextChunker>>,
    min_width: i32,
    min_height: i32,
    modality: Option<Modality>,
}

impl Builder {
    pub fn tasks(mut self, tasks: Vec<String>) -> Self {
        self.tasks = tasks;
        self
    }

    /// `None` (the default): every type.
    pub fn include(mut self, include: Option<BTreeSet<MediaType>>) -> Self {
        self.include = include;
        self
    }

    pub fn exclude(mut self, exclude: Option<BTreeSet<MediaType>>) -> Self {
        self.exclude = exclude;
        self
    }

    /// `maxChunks(n)`: units per document; -1 (the default) for no limit.
    pub fn max_chunks(mut self, max_chunks: i32) -> Self {
        self.max_chunks = max_chunks;
        self
    }

    /// `maxBytes(n)`: the largest unit accepted; -1 (the default) for no
    /// limit.
    pub fn max_bytes(mut self, max_bytes: i64) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn chunker(mut self, chunker: Option<Arc<dyn TextChunker>>) -> Self {
        self.chunker = chunker;
        self
    }

    /// `minSize(minWidth, minHeight)`: `IMAGES` only, the smallest image
    /// taken; 2 x 2 by default, 0 for any.
    pub fn min_size(mut self, min_width: i32, min_height: i32) -> Self {
        self.min_width = min_width;
        self.min_height = min_height;
        self
    }

    /// `modality(m)`: required for `MEDIA`; implied by the input kind
    /// otherwise.
    pub fn modality(mut self, modality: Option<Modality>) -> Self {
        self.modality = modality;
        self
    }

    pub fn build(self) -> InferenceBinding {
        InferenceBinding {
            id: self.id,
            engine: self.engine,
            input: self.input,
            tasks: self.tasks,
            include: self.include.unwrap_or_default(),
            exclude: self.exclude.unwrap_or_default(),
            max_chunks: self.max_chunks,
            max_bytes: self.max_bytes,
            enabled: self.enabled,
            chunker: self.chunker,
            min_width: self.min_width,
            min_height: self.min_height,
            modality: self.modality.or_else(|| Modality::implied(self.input)),
        }
    }
}

impl InferenceBinding {
    /// `builder(id, engine, input)`: the three things every binding
    /// needs; everything else has a default (tasks `["embed"]`).
    pub fn builder(id: &str, engine: &str, input: InputKind) -> Builder {
        Builder {
            id: id.to_string(),
            engine: engine.to_string(),
            input,
            tasks: vec!["embed".to_string()],
            include: None,
            exclude: None,
            max_chunks: -1,
            max_bytes: -1,
            enabled: true,
            chunker: None,
            min_width: DEFAULT_MIN_PIXELS,
            min_height: DEFAULT_MIN_PIXELS,
            modality: None,
        }
    }

    pub fn get_id(&self) -> &str {
        &self.id
    }

    pub fn get_engine(&self) -> &str {
        &self.engine
    }

    pub fn get_input(&self) -> InputKind {
        self.input
    }

    pub fn get_tasks(&self) -> &[String] {
        &self.tasks
    }

    /// `getMaxChunks()`: units per document; -1 for no limit.
    pub fn get_max_chunks(&self) -> i32 {
        self.max_chunks
    }

    /// `getMaxBytes()`: the largest unit accepted; -1 for no limit.
    pub fn get_max_bytes(&self) -> i64 {
        self.max_bytes
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// `getModality()`: `None` for a `MEDIA` binding that named none.
    pub fn get_modality(&self) -> Option<Modality> {
        self.modality
    }

    /// `getChunker()`: `None` means the whole text is one chunk.
    pub fn get_chunker(&self) -> Option<&Arc<dyn TextChunker>> {
        self.chunker.as_ref()
    }

    pub fn get_min_width(&self) -> i32 {
        self.min_width
    }

    pub fn get_min_height(&self) -> i32 {
        self.min_height
    }

    /// `accepts(kind, type, target)`: as [`accepts`](Self::accepts), and
    /// an image's recorded size (`tiff:ImageWidth`, `tiff:ImageLength`)
    /// must reach the minimum when known.
    pub fn accepts_target(
        &self,
        kind: InputKind,
        type_: Option<&MediaType>,
        target: Option<&Metadata>,
    ) -> bool {
        if !self.accepts(kind, type_) {
            return false;
        }
        let Some(target) = target.filter(|_| kind == InputKind::Images) else {
            return true;
        };
        let width = target.get_int(&tiff::IMAGE_WIDTH);
        let height = target.get_int(&tiff::IMAGE_LENGTH);
        width.is_none_or(|w| w >= self.min_width) && height.is_none_or(|h| h >= self.min_height)
    }

    /// `accepts(kind, type)`: this binding's input kind, and the base type
    /// in `include` (when any) and not in `exclude`; `type/*` matches a
    /// whole top-level type.
    pub fn accepts(&self, kind: InputKind, type_: Option<&MediaType>) -> bool {
        let Some(type_) = type_.filter(|_| kind == self.input) else {
            return false;
        };
        let base = type_.base_type();
        if !self.include.is_empty() && !matches(&self.include, &base) {
            return false;
        }
        !matches(&self.exclude, &base)
    }
}

fn matches(set: &BTreeSet<MediaType>, base: &MediaType) -> bool {
    set.iter()
        .any(|t| t == base || (t.subtype() == "*" && t.type_() == base.type_()))
}
