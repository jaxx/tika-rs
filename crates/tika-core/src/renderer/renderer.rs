// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.renderer.Renderer`, `CompositeRenderer`,
//! `RenderingState` and `RenderingTracker`.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::metadata::{Metadata, dublin_core};
use crate::mime::MediaType;
use crate::parser::ParseContext;
use crate::renderer::{RenderRequest, RenderResults};

/// `Renderer`: renders documents (PDF pages, parts of pages, other types)
/// to images. Shared as `Arc<dyn Renderer>`.
pub trait Renderer: fmt::Debug + Send + Sync {
    /// `getSupportedTypes(context)`.
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType>;

    /// `render(tis, metadata, parseContext, requests...)`.
    fn render(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        context: &mut ParseContext,
        requests: &[&dyn RenderRequest],
    ) -> Result<RenderResults, TikaError>;
}

/// `CompositeRenderer`: picks the renderer for the document's type.
pub struct CompositeRenderer {
    renderers: HashMap<MediaType, Arc<dyn Renderer>>,
}

impl fmt::Debug for CompositeRenderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CompositeRenderer")
            .field("types", &self.renderers.keys().collect::<BTreeSet<_>>())
            .finish()
    }
}

impl CompositeRenderer {
    /// `new CompositeRenderer(renderers)`: each renderer for the types it
    /// supports (asked with an empty context); a later one wins a type.
    pub fn new(renderers: Vec<Arc<dyn Renderer>>) -> Self {
        let empty = ParseContext::new();
        let mut map = HashMap::new();
        for renderer in renderers {
            for mt in renderer.get_supported_types(&empty) {
                map.insert(mt, Arc::clone(&renderer));
            }
        }
        CompositeRenderer { renderers: map }
    }

    /// `getLeafRenderer(mt)`.
    pub fn get_leaf_renderer(&self, mt: &MediaType) -> Option<Arc<dyn Renderer>> {
        self.renderers.get(mt).cloned()
    }
}

impl Renderer for CompositeRenderer {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        self.renderers.keys().cloned().collect()
    }

    /// The type comes from `TikaCoreProperties.TYPE`, which is `dc:type`
    /// (as Java), not `Content-Type`.
    fn render(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        context: &mut ParseContext,
        requests: &[&dyn RenderRequest],
    ) -> Result<RenderResults, TikaError> {
        let Some(media_type_string) = metadata.get(&dublin_core::TYPE).map(str::to_string) else {
            return Err(TikaError::tika("need to specify file type in metadata"));
        };
        let Some(mt) = MediaType::parse(&media_type_string) else {
            return Err(TikaError::tika(format!(
                "can't parse mediaType: {media_type_string}"
            )));
        };
        let Some(renderer) = self.renderers.get(&mt) else {
            return Err(TikaError::tika(format!(
                "I regret I can't find a renderer for {mt}"
            )));
        };
        renderer.render(tis, metadata, context, requests)
    }
}

/// `RenderingState`: per-file rendering state, reset in the context at the
/// start of each parse (no fields yet, as in Java).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderingState;

/// `RenderingTracker`: unique ids for rendered images across a document
/// and its embedded documents; lives in the context.
#[derive(Debug, Default)]
pub struct RenderingTracker {
    id: AtomicI32,
}

impl RenderingTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// `getNextId()`: 1, 2, 3, ...
    pub fn get_next_id(&self) -> i32 {
        self.id.fetch_add(1, Ordering::SeqCst) + 1
    }
}
