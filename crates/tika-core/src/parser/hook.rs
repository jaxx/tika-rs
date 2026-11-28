// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.hook`: `ParseHook` and `ParseHooks`
//! (with `ParseHooks.Run`).
//!
//! A hook sees every document a parse touches, at the entry point that
//! already sees each one once: the auto-detect parser, after detection. It
//! is built at config load, carried in the [`ParseContext`] for the
//! top-level parse, and may ask for a document's bytes after its own parser
//! has run.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::metadata::{Metadata, tika_core_properties};
use crate::mime::MediaType;
use crate::parser::ParseContext;

/// `ParseHook`. Every method has Java's do-nothing default.
///
/// The metadata of a document a hook receives as `parent`, and the
/// `document` of the page methods, are copies (Java: the live objects; see
/// [`Run`]). The methods take the context mutably: a hook keeps its
/// per-parse state there.
pub trait ParseHook: Send + Sync {
    /// `start(root, context)`: top of the top-level parse; a hook may
    /// refuse the request.
    fn start(&self, _root: &mut Metadata, _context: &mut ParseContext) -> Result<(), TikaError> {
        Ok(())
    }

    /// `wants(type, metadata, context)`: whether this hook wants the bytes
    /// of a document of this detected type.
    fn wants(
        &self,
        _type: &MediaType,
        _metadata: &Metadata,
        _context: &mut ParseContext,
    ) -> Result<bool, TikaError> {
        Ok(false)
    }

    /// `offer(type, metadata, parent, bytes, context)`: after the
    /// document's parser ran cleanly. `bytes` is the document pinned to a
    /// file for this call only; `parent` is the document it is embedded
    /// in, `None` at the top level. Java declares `IOException` and
    /// `TikaException` and catches `RuntimeException` too: all are `Err`.
    fn offer(
        &self,
        _type: &MediaType,
        _metadata: &mut Metadata,
        _parent: Option<&Metadata>,
        _bytes: &Path,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        Ok(())
    }

    /// `wantsPages(renderType, document, context)`: whether this hook wants
    /// the pages of the document being parsed rendered as images of this
    /// type. Its parser asks once, before rendering anything for the hooks.
    fn wants_pages(
        &self,
        _render_type: &MediaType,
        _document: &Metadata,
        _context: &mut ParseContext,
    ) -> Result<bool, TikaError> {
        Ok(false)
    }

    /// `offerPage(type, document, parent, page, bytes, context)`: a page of
    /// `document` rendered by its own parser; `page` is 1-based.
    #[allow(clippy::too_many_arguments)]
    fn offer_page(
        &self,
        _type: &MediaType,
        _document: &Metadata,
        _parent: Option<&Metadata>,
        _page: i32,
        _bytes: &Path,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        Ok(())
    }

    /// `end(root, failed, context)`: end of the top-level parse; `failed`
    /// when the parse threw. Java declares nothing; `Err` stands for the
    /// `RuntimeException` it catches.
    fn end(
        &self,
        _root: &mut Metadata,
        _failed: bool,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        Ok(())
    }

    /// Java `getClass().getName()`, for the log; the warning uses its
    /// last segment (`getSimpleName()`).
    fn class_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }
}

/// Java `getSimpleName()` of a class name or a Rust type path.
fn simple_name(class_name: &str) -> &str {
    let tail = class_name.rsplit("::").next().unwrap_or(class_name);
    tail.rsplit(['.', '$']).next().unwrap_or(tail)
}

/// One open document of a [`Run`].
#[derive(Debug)]
struct Frame {
    /// address of the caller's metadata: identity only, never dereferenced
    live: usize,
    /// a copy taken at [`Run::enter`]
    metadata: Metadata,
    id_path: Option<String>,
    /// warnings for the live metadata, added at [`Run::exit`]
    warnings: Vec<String>,
}

#[derive(Debug, Default)]
struct RunState {
    /// outermost first
    open: Vec<Frame>,
    embedded: i32,
}

/// `ParseHooks.Run`: marks a top-level parse in progress and tracks the
/// documents being parsed. In the context during the parse.
///
/// Java keeps each document's live `Metadata`. A Rust parse owns its
/// metadata, so a frame keeps a copy taken at [`enter`](Self::enter) (with
/// the detected type, without what the document's parser sets later) and
/// the address of the original for [`id_path`](Self::id_path)'s identity
/// test. What Java writes to the live current document mid-parse (page
/// offer warnings) is queued and added at [`exit`](Self::exit).
#[derive(Debug, Default)]
pub struct Run {
    state: Mutex<RunState>,
}

fn address(metadata: &Metadata) -> usize {
    std::ptr::from_ref(metadata) as usize
}

impl Run {
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> MutexGuard<'_, RunState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `enter(metadata)`: enters a document; returns (a copy of) the one
    /// whose parser embedded it, `None` at the top. A document the
    /// recursive wrapper did not number gets an id path in the wrapper's
    /// scheme.
    pub fn enter(&self, metadata: &Metadata) -> Option<Metadata> {
        let mut state = self.state();
        let mut id_path = metadata
            .get(&tika_core_properties::EMBEDDED_ID_PATH)
            .map(str::to_string);
        let parent = state
            .open
            .last()
            .map(|f| (f.id_path.clone(), f.metadata.clone()));
        if id_path.is_none()
            && let Some((parent_path, _)) = &parent
        {
            state.embedded += 1;
            id_path = Some(format!(
                "{}/{}",
                parent_path.as_deref().unwrap_or(""),
                state.embedded
            ));
        }
        state.open.push(Frame {
            live: address(metadata),
            metadata: metadata.clone(),
            id_path,
            warnings: Vec::new(),
        });
        parent.map(|(_, m)| m)
    }

    /// `exit()`: leaves the current document, adding to `metadata` (the
    /// document's own) what was queued for it.
    pub fn exit(&self, metadata: &mut Metadata) {
        let frame = self.state().open.pop();
        for warning in frame.into_iter().flat_map(|f| f.warnings) {
            metadata.add(&tika_core_properties::TIKA_META_EXCEPTION_WARNING, &warning);
        }
    }

    /// `current()`: (a copy of) the document whose parser is running;
    /// `None` between documents.
    pub fn current(&self) -> Option<Metadata> {
        self.state().open.last().map(|f| f.metadata.clone())
    }

    /// `parent()`: (a copy of) the document the current one is embedded
    /// in; `None` at the top.
    pub fn parent(&self) -> Option<Metadata> {
        let state = self.state();
        let n = state.open.len();
        (n >= 2).then(|| state.open[n - 2].metadata.clone())
    }

    /// `idPath(metadata)`: the id path of an open document, by identity
    /// with the metadata given to [`enter`](Self::enter); `None` for the
    /// top-level one or a closed one.
    pub fn id_path(&self, metadata: &Metadata) -> Option<String> {
        let live = address(metadata);
        self.state()
            .open
            .iter()
            .rev()
            .find(|f| f.live == live)
            .and_then(|f| f.id_path.clone())
    }

    /// The id path of the document the current one is embedded in (the
    /// frame below the current one); `None` at the top. The parent a hook
    /// receives is a copy, so it stands in for `idPath(parent)`.
    pub fn parent_id_path(&self) -> Option<String> {
        let state = self.state();
        let n = state.open.len();
        (n >= 2)
            .then(|| state.open[n - 2].id_path.clone())
            .flatten()
    }

    /// Whether a document is open (Java: `current() != null`).
    fn has_current(&self) -> bool {
        !self.state().open.is_empty()
    }

    /// Queues a warning for the current document.
    fn warn_current(&self, warning: String) {
        if let Some(frame) = self.state().open.last_mut() {
            frame.warnings.push(warning);
        }
    }
}

/// `ParseHooks`: the hooks a parse runs, in config order. Pinning and
/// offering never fail a document: a problem is a warning on that
/// document's metadata. In the context as `Arc<ParseHooks>`.
#[derive(Clone, Default)]
pub struct ParseHooks {
    hooks: Vec<Arc<dyn ParseHook>>,
}

impl ParseHooks {
    pub fn new(hooks: Vec<Arc<dyn ParseHook>>) -> Self {
        ParseHooks { hooks }
    }

    /// `getHooks()`.
    pub fn get_hooks(&self) -> &[Arc<dyn ParseHook>] {
        &self.hooks
    }

    /// `isEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.hooks.is_empty()
    }

    /// `start(root, context)`: the first refusal fails the parse.
    pub fn start(&self, root: &mut Metadata, context: &mut ParseContext) -> Result<(), TikaError> {
        for hook in &self.hooks {
            hook.start(root, context)?;
        }
        Ok(())
    }

    /// `pin(type, metadata, tis, context)`: the document's bytes as a file
    /// when a hook wants them, else `None`. Every hook is asked.
    pub fn pin(
        &self,
        type_: &MediaType,
        metadata: &mut Metadata,
        tis: &mut TikaInputStream,
        context: &mut ParseContext,
    ) -> Result<Option<PathBuf>, TikaError> {
        let mut wanted = false;
        for hook in &self.hooks {
            wanted |= hook.wants(type_, metadata, context)?;
        }
        if !wanted {
            return Ok(None);
        }
        match tis.get_path() {
            Ok(path) => Ok(Some(path)),
            Err(e) => {
                metadata.add(
                    &tika_core_properties::TIKA_META_EXCEPTION_WARNING,
                    &format!("parse hook: could not pin bytes: {e}"),
                );
                Ok(None)
            }
        }
    }

    /// `offer(type, metadata, parent, bytes, context)`: a failing hook is a
    /// warning on the document.
    pub fn offer(
        &self,
        type_: &MediaType,
        metadata: &mut Metadata,
        parent: Option<&Metadata>,
        bytes: &Path,
        context: &mut ParseContext,
    ) {
        for hook in &self.hooks {
            if let Err(e) = hook.offer(type_, metadata, parent, bytes, context) {
                log::warn!("parse hook {} failed on {type_}: {e}", hook.class_name());
                metadata.add(
                    &tika_core_properties::TIKA_META_EXCEPTION_WARNING,
                    &format!("parse hook {}: {e}", simple_name(hook.class_name())),
                );
            }
        }
    }

    /// `wantsPages(renderType, context)`: whether any hook wants the
    /// current document's pages rendered as images of this type; `false`
    /// outside a run. The calling parser passes its own metadata as the
    /// document (Java takes the run's current one: the same object).
    pub fn wants_pages(
        &self,
        render_type: &MediaType,
        document: &Metadata,
        context: &mut ParseContext,
    ) -> Result<bool, TikaError> {
        if !context.get::<Run>().is_some_and(Run::has_current) {
            return Ok(false);
        }
        for hook in &self.hooks {
            if hook.wants_pages(render_type, document, context)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `offerPage(type, page, bytes, context)`: a rendered page of the
    /// current document, from its own parser (`document`, as in
    /// [`wants_pages`](Self::wants_pages)); never fails it. A failing hook's
    /// warning reaches the document when it leaves the run.
    pub fn offer_page(
        &self,
        type_: &MediaType,
        page: i32,
        bytes: &Path,
        document: &Metadata,
        context: &mut ParseContext,
    ) {
        let Some(run) = context.get_arc::<Run>().filter(|r| r.has_current()) else {
            return;
        };
        let parent = run.parent();
        for hook in &self.hooks {
            if let Err(e) = hook.offer_page(type_, document, parent.as_ref(), page, bytes, context)
            {
                log::warn!(
                    "parse hook {} failed on page {page}: {e}",
                    hook.class_name()
                );
                run.warn_current(format!(
                    "parse hook {} on page {page}: {e}",
                    simple_name(hook.class_name())
                ));
            }
        }
    }

    /// `end(root, failed, context)`: a failing hook is a warning on the
    /// root.
    pub fn end(&self, root: &mut Metadata, failed: bool, context: &mut ParseContext) {
        for hook in &self.hooks {
            if let Err(e) = hook.end(root, failed, context) {
                log::warn!("parse hook {} failed at end: {e}", hook.class_name());
                root.add(
                    &tika_core_properties::TIKA_META_EXCEPTION_WARNING,
                    &format!("parse hook {}: {e}", simple_name(hook.class_name())),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::simple_name;

    #[test]
    fn simple_names() {
        assert_eq!("Hook", simple_name("org.apache.tika.Outer$Hook"));
        assert_eq!("Hook", simple_name("my_crate::hooks::Hook"));
        assert_eq!("Hook", simple_name("Hook"));
    }
}
