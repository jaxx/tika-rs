// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.InferenceDispatcher`.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use super::SharedMetadata;
use super::inference_unit::{lock, placed, shared};
use super::{
    Engine, InferenceBinding, InferenceSelection, InferenceTask, InferenceUnit, InputKind,
};
use crate::config::{TempLimits, parse_context_config};
use crate::error::TikaError;
use crate::extractor::EmbeddedMetadataLookup;
use crate::io::TemporaryResources;
use crate::java::java_is_blank;
use crate::java::util::JavaHashMap;
use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::mime::{MediaType, OCTET_STREAM};
use crate::parser::ParseContext;
use crate::parser::hook::{ParseHook, Run};

/// `MAX_MEDIA_UNITS`: media files one document tree may hold for a
/// binding.
pub const MAX_MEDIA_UNITS: usize = 1000;

/// `Bound`: a binding resolved to its engine and tasks.
#[derive(Clone)]
pub struct Bound {
    binding: InferenceBinding,
    engine: Arc<dyn Engine>,
    tasks: Vec<Arc<dyn InferenceTask>>,
}

impl Bound {
    pub fn new(
        binding: InferenceBinding,
        engine: Arc<dyn Engine>,
        tasks: Vec<Arc<dyn InferenceTask>>,
    ) -> Self {
        Bound {
            binding,
            engine,
            tasks,
        }
    }

    pub fn binding(&self) -> &InferenceBinding {
        &self.binding
    }

    pub fn engine(&self) -> &Arc<dyn Engine> {
        &self.engine
    }

    pub fn tasks(&self) -> &[Arc<dyn InferenceTask>] {
        &self.tasks
    }
}

/// The per-parse buffer, in the context from the first offer to the
/// flush (Java's `State`).
struct State {
    tmp: TemporaryResources,
    inner: Mutex<StateInner>,
}

#[derive(Default)]
struct StateInner {
    /// binding id → its units, in first-offer order (a `LinkedHashMap`)
    by_binding: Vec<(String, Vec<InferenceUnit>)>,
    /// reason → count, in first-drop order
    dropped: Vec<(String, i32)>,
    /// `None` until resolved; then `None` inside for every enabled binding
    selected: Option<Option<HashSet<String>>>,
}

impl State {
    fn lock(&self) -> MutexGuard<'_, StateInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl StateInner {
    fn drop_one(&mut self, reason: String) {
        match self.dropped.iter_mut().find(|(r, _)| *r == reason) {
            Some((_, n)) => *n += 1,
            None => self.dropped.push((reason, 1)),
        }
    }

    fn units(&mut self, id: &str) -> &mut Vec<InferenceUnit> {
        let at = match self.by_binding.iter().position(|(b, _)| b == id) {
            Some(at) => at,
            None => {
                self.by_binding.push((id.to_string(), Vec::new()));
                self.by_binding.len() - 1
            }
        };
        &mut self.by_binding[at].1
    }
}

/// `InferenceDispatcher`: matches offered units against the inference
/// bindings and runs the tasks. Built once at config load and run as a
/// [`ParseHook`]. Units are buffered per binding for the whole top-level
/// parse and flushed at its end, so a document tree is one request per
/// binding; failures mark the document and never fail the parse. `TEXT`
/// is not offered during the parse: whoever holds the finished metadata
/// list runs [`text`](Self::text) over it.
///
/// Java's units hold the live `Metadata` objects; a Rust parse owns its
/// metadata, so a unit holds copies taken at the offer, and the flush
/// aims it at shared handles for the metadata still read (the root, the
/// copies the recursive wrapper kept), which it writes back when the
/// tasks are done.
#[derive(Clone)]
pub struct InferenceDispatcher {
    bound: Vec<Bound>,
}

impl InferenceDispatcher {
    pub fn new(bound: Vec<Bound>) -> Self {
        InferenceDispatcher { bound }
    }

    /// `getBound()`.
    pub fn get_bound(&self) -> &[Bound] {
        &self.bound
    }

    /// `wants(kind, type, context)`: whether any binding that runs for
    /// this request takes this kind and type.
    pub fn wants_input(
        &self,
        kind: InputKind,
        type_: &MediaType,
        context: &mut ParseContext,
    ) -> Result<bool, TikaError> {
        for b in &self.bound {
            if self.runs(&b.binding, context)? && b.binding.accepts(kind, Some(type_)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `offer(kind, type, target, parent, source, context)`: buffers the
    /// bytes at `source` for every binding that takes them; dropped past a
    /// binding's budget. The top-level document's own file is referenced;
    /// anything else is copied into a file the dispatcher owns.
    pub fn offer_input(
        &self,
        kind: InputKind,
        type_: &MediaType,
        target: &Metadata,
        parent: Option<&Metadata>,
        source: &Path,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.offer_unit(kind, type_, target, parent, source, -1, context)
    }

    #[allow(clippy::too_many_arguments)]
    fn offer_unit(
        &self,
        kind: InputKind,
        type_: &MediaType,
        target: &Metadata,
        parent: Option<&Metadata>,
        source: &Path,
        page: i32,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let state = state(context);
        let size = fs::metadata(source)?.len() as i64;
        let mut unit: Option<InferenceUnit> = None;
        for b in &self.bound {
            let binding = &b.binding;
            if !self.runs(binding, context)?
                || !binding.accepts_target(kind, Some(type_), Some(target))
            {
                continue;
            }
            let id = binding.get_id();
            let mut inner = state.lock();
            // a media unit is the whole file; maxBytes and maxChunks bound
            // its segments, in the task
            if kind != InputKind::Media
                && binding.get_max_bytes() >= 0
                && size > binding.get_max_bytes()
            {
                inner.drop_one(format!("{id} over maxBytes"));
                continue;
            }
            let held = inner.units(id).len();
            if kind != InputKind::Media
                && binding.get_max_chunks() >= 0
                && held >= binding.get_max_chunks() as usize
            {
                inner.drop_one(format!("{id} over maxChunks"));
                continue;
            }
            // a media unit is a held copy of a whole file
            if kind == InputKind::Media && held >= MAX_MEDIA_UNITS {
                inner.drop_one(format!("{id} over {MAX_MEDIA_UNITS} media files"));
                continue;
            }
            if unit.is_none() {
                let run = context.get::<Run>();
                let target_id_path = id_path(target, run, false);
                let parent_id_path = parent.and_then(|p| id_path(p, run, true));
                let path = held_copy(source, parent.is_some(), page, &state.tmp)?;
                unit = Some(InferenceUnit::with_id_paths(
                    kind,
                    type_.clone(),
                    shared(target.clone()),
                    parent.map(|p| shared(p.clone())),
                    target_id_path,
                    parent_id_path,
                    &path,
                    page,
                )?);
            }
            inner.units(id).push(unit.clone().expect("made above"));
        }
        Ok(())
    }

    /// `flush(root, context)`: runs every binding's tasks over its
    /// buffered units, then clears the buffer and its files. A task's
    /// failure is a warning on the root; a temp limit fails the flush.
    pub fn flush(&self, root: &mut Metadata, context: &mut ParseContext) -> Result<(), TikaError> {
        let Some(state) = context.get_arc::<State>() else {
            return Ok(());
        };
        context.set::<State>(None);
        let lookup = context.get::<EmbeddedMetadataLookup>().cloned();
        let root_handle = shared(std::mem::take(root));
        let mut kept = Kept::default();
        let result = self.run_buffered(&state, &root_handle, lookup.as_ref(), &mut kept, context);
        // the writes land on what is read: the root and the kept copies
        // (copied back: a task may still hold the units, as Java's do)
        *root = lock(&root_handle).clone();
        if let Some(lookup) = &lookup {
            for (id_path, metadata) in kept.0 {
                lookup.replace_kept(&id_path, lock(&metadata).clone());
            }
        }
        if let Err(e) = state.tmp.close() {
            log::warn!("could not delete inference temp files: {e}");
        }
        result
    }

    fn run_buffered(
        &self,
        state: &State,
        root: &SharedMetadata,
        lookup: Option<&EmbeddedMetadataLookup>,
        kept: &mut Kept,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let (by_binding, dropped) = {
            let mut inner = state.lock();
            (
                std::mem::take(&mut inner.by_binding),
                std::mem::take(&mut inner.dropped),
            )
        };
        for b in &self.bound {
            let id = b.binding.get_id();
            let Some((_, units)) = by_binding.iter().find(|(k, _)| k == id) else {
                continue;
            };
            if units.is_empty() {
                continue;
            }
            let aimed = aim(units, root, lookup, kept);
            run_tasks(b, &aimed, root, context)?;
        }
        let mut root = lock(root);
        for (reason, count) in dropped {
            root.add(
                &tika_core_properties::TIKA_META_EXCEPTION_WARNING,
                &format!("inference binding {reason}: skipped {count} units"),
            );
        }
        Ok(())
    }

    /// `discard(context)`: clears the buffer and its files without running
    /// anything.
    pub fn discard(&self, context: &mut ParseContext) {
        let Some(state) = context.get_arc::<State>() else {
            return;
        };
        context.set::<State>(None);
        if let Err(e) = state.tmp.close() {
            log::warn!("could not delete inference temp files: {e}");
        }
    }

    /// `text(metadataList, context)`: the `TEXT` stage, over the finished
    /// metadata list of a document tree, so every document's text goes to
    /// the engine in one pass. Call it after the parse and before any
    /// metadata filters. A document that released other inputs to
    /// inference (`tk:inference-released` without `TEXT`) is skipped.
    /// Failures mark the first document of the list; the tasks' writes
    /// land on the list's documents.
    pub fn text(
        &self,
        metadata_list: &mut [Metadata],
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if metadata_list.is_empty() {
            return Ok(());
        }
        let handles: Vec<SharedMetadata> = metadata_list
            .iter_mut()
            .map(|m| shared(std::mem::take(m)))
            .collect();
        let result = self.text_stage(&handles, context);
        for (slot, handle) in metadata_list.iter_mut().zip(&handles) {
            *slot = lock(handle).clone();
        }
        result
    }

    fn text_stage(
        &self,
        handles: &[SharedMetadata],
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let root = &handles[0];
        for b in self.running(InputKind::Text, context)? {
            let binding = &b.binding;
            let mut units = Vec::new();
            let mut skipped = 0;
            for handle in handles {
                let (text, type_) = {
                    let metadata = lock(handle);
                    let Some(text) = metadata.get(&*tika_core_properties::TIKA_CONTENT) else {
                        continue;
                    };
                    if java_is_blank(text) || !released_text(&metadata) {
                        continue;
                    }
                    let type_ = metadata
                        .get(&*http_headers::CONTENT_TYPE)
                        .and_then(MediaType::parse);
                    (text.to_string(), type_)
                };
                let accepted = type_.as_ref().unwrap_or(&OCTET_STREAM);
                if !binding.accepts(InputKind::Text, Some(accepted)) {
                    continue;
                }
                if binding.get_max_bytes() >= 0 && text.len() as i64 > binding.get_max_bytes() {
                    skipped += 1;
                    continue;
                }
                units.push(InferenceUnit::for_text(type_, handle.clone(), None, &text));
            }
            if skipped > 0 {
                lock(root).add(
                    &tika_core_properties::TIKA_META_EXCEPTION_WARNING,
                    &format!(
                        "inference binding {} over maxBytes: skipped {skipped} units",
                        binding.get_id()
                    ),
                );
            }
            if units.is_empty() {
                continue;
            }
            run_tasks(&b, &units, root, context)?;
        }
        Ok(())
    }

    /// The bindings of this kind that run for the request: enabled and
    /// selected.
    fn running(
        &self,
        kind: InputKind,
        context: &mut ParseContext,
    ) -> Result<Vec<Bound>, TikaError> {
        let mut result = Vec::new();
        for b in &self.bound {
            if b.binding.get_input() == kind && self.runs(&b.binding, context)? {
                result.push(b.clone());
            }
        }
        Ok(result)
    }

    fn runs(
        &self,
        binding: &InferenceBinding,
        context: &mut ParseContext,
    ) -> Result<bool, TikaError> {
        if !binding.is_enabled() {
            return Ok(false);
        }
        let selected = self.selected(context)?;
        Ok(selected.is_none_or(|s| s.contains(binding.get_id())))
    }

    /// The binding ids this request runs, resolved once per parse; `None`
    /// for every enabled one.
    fn selected(&self, context: &mut ParseContext) -> Result<Option<HashSet<String>>, TikaError> {
        let state = state(context);
        if let Some(selected) = &state.lock().selected {
            return Ok(selected.clone());
        }
        let selection = match context.get::<InferenceSelection>() {
            Some(s) => s.clone(),
            None => parse_context_config::get_config(
                Some(context),
                "inference",
                Some(InferenceSelection::default()),
            )
            .map_err(|e| TikaError::tika("invalid \"inference\" in parse-context").with_source(e))?
            .unwrap_or_default(),
        };
        let result = if !selection.is_enabled() {
            Some(HashSet::new())
        } else if selection.get_bindings().is_empty() {
            None
        } else {
            // Java prints the ids as a HashSet<String>
            let mut known: JavaHashMap<()> = JavaHashMap::new();
            for b in &self.bound {
                known.put(b.binding.get_id(), ());
            }
            for id in selection.get_bindings() {
                if known.get(id).is_none() {
                    let names: Vec<&str> = known.iter().map(|(k, _)| k).collect();
                    return Err(TikaError::tika(format!(
                        "\"inference\" in parse-context names binding \"{id}\", which is not \
                         configured; configured: [{}]",
                        names.join(", ")
                    )));
                }
            }
            Some(selection.get_bindings().iter().cloned().collect())
        };
        state.lock().selected = Some(result.clone());
        Ok(result)
    }

    /// The units buffered for a binding (Java's tests read the package-
    /// private `State`).
    #[doc(hidden)]
    pub fn buffered(&self, context: &ParseContext, binding_id: &str) -> Vec<InferenceUnit> {
        context
            .get::<State>()
            .and_then(|s| {
                s.lock()
                    .by_binding
                    .iter()
                    .find(|(id, _)| id == binding_id)
                    .map(|(_, u)| u.clone())
            })
            .unwrap_or_default()
    }

    /// Whether a parse's buffer is in the context.
    #[doc(hidden)]
    pub fn has_buffer(context: &ParseContext) -> bool {
        context.get::<State>().is_some()
    }
}

/// Runs a binding's tasks: a temp limit stops the flush, any other
/// failure (a panic included, Java's `RuntimeException`) is a warning.
fn run_tasks(
    b: &Bound,
    units: &[InferenceUnit],
    root: &SharedMetadata,
    context: &mut ParseContext,
) -> Result<(), TikaError> {
    for task in &b.tasks {
        let result = catch_unwind(AssertUnwindSafe(|| {
            task.run(&b.binding, units, b.engine.as_ref(), context)
        }))
        .unwrap_or_else(|p| Err(TikaError::from_panic(&*p)));
        match result {
            Ok(()) => {}
            Err(e @ TikaError::TempLimitReached { .. }) => return Err(e),
            Err(e) => {
                let id = b.binding.get_id();
                log::warn!("inference binding {id} failed: {e}");
                lock(root).add(
                    &tika_core_properties::TIKA_META_EXCEPTION_WARNING,
                    &format!("inference binding {id}: {}", message(&e)),
                );
            }
        }
    }
    Ok(())
}

/// Java `getMessage()`.
fn message(e: &TikaError) -> String {
    e.to_string()
}

/// The kept copies fetched during a flush, by id path, to write back.
#[derive(Default)]
struct Kept(Vec<(String, SharedMetadata)>);

impl Kept {
    fn get(&mut self, lookup: &EmbeddedMetadataLookup, id_path: &str) -> Option<SharedMetadata> {
        if let Some((_, m)) = self.0.iter().find(|(p, _)| p == id_path) {
            return Some(m.clone());
        }
        let metadata = shared(lookup.kept(Some(id_path))?);
        self.0.push((id_path.to_string(), metadata.clone()));
        Some(metadata)
    }
}

/// `aim(units, root, lookup)`: aims units at the metadata still read.
/// Under the wrapper that is the copy it kept for the unit's document and
/// parent; without one the parse hands back `root` alone, so everything
/// lands there. A document without an id path is the top-level one, the
/// root (Java tells by object identity).
fn aim(
    units: &[InferenceUnit],
    root: &SharedMetadata,
    lookup: Option<&EmbeddedMetadataLookup>,
    kept: &mut Kept,
) -> Vec<InferenceUnit> {
    units
        .iter()
        .map(|unit| {
            let Some(lookup) = lookup else {
                let target = if unit.get_parent().is_none() {
                    root.clone()
                } else {
                    unit.get_target().clone()
                };
                let parent = unit.get_parent().map(|p| match unit.get_parent_id_path() {
                    None => root.clone(),
                    Some(_) => p.clone(),
                });
                return unit.aimed(target, parent, root.clone());
            };
            let resolve =
                |id_path: Option<&str>, own: &SharedMetadata, kept: &mut Kept| match id_path {
                    None => root.clone(),
                    Some(p) => kept.get(lookup, p).unwrap_or_else(|| own.clone()),
                };
            let target = resolve(unit.get_target_id_path(), unit.get_target(), kept);
            let parent = unit
                .get_parent()
                .map(|p| resolve(unit.get_parent_id_path(), p, kept));
            let destination = placed(&target, parent.as_ref(), unit.get_target_id_path());
            unit.aimed(target, parent, destination)
        })
        .collect()
}

/// `idPath(metadata, run)`: the wrapper's id path, or the run's for a
/// document it did not number; `None` at the top. The parent a hook gets
/// is a copy, so its id path is the run's parent frame's (Java finds the
/// live object).
fn id_path(metadata: &Metadata, run: Option<&Run>, is_parent: bool) -> Option<String> {
    if let Some(p) = metadata.get(&tika_core_properties::EMBEDDED_ID_PATH) {
        return Some(p.to_string());
    }
    let run = run?;
    if is_parent {
        run.parent_id_path()
    } else {
        run.id_path(metadata)
    }
}

/// `held(source, parent, page, state)`: the source itself for the
/// top-level document's bytes; a dispatcher-owned copy otherwise.
fn held_copy(
    source: &Path,
    has_parent: bool,
    page: i32,
    tmp: &TemporaryResources,
) -> Result<PathBuf, TikaError> {
    if !has_parent && page < 0 {
        return Ok(source.to_path_buf());
    }
    let copy = tmp.create_temp_file("")?;
    let mut out = tmp.new_output_stream(&copy)?;
    io::copy(&mut File::open(source)?, &mut out)?;
    out.flush()?;
    Ok(copy)
}

/// Whether a document released its text: absent means it did; a list
/// without `TEXT` means it did not.
fn released_text(metadata: &Metadata) -> bool {
    let released = metadata.get_values(&*tika_core_properties::INFERENCE_RELEASED);
    released.is_empty() || released.iter().any(|r| r == InputKind::Text.name())
}

/// `kindOf(type, metadata)`: a page render emitted as an embedded
/// document is a page, not an image, so `PAGES` only (offered by its
/// renderer).
fn kind_of(type_: &MediaType, metadata: &Metadata) -> Option<InputKind> {
    if metadata.get(&tika_core_properties::EMBEDDED_RESOURCE_TYPE) == Some("RENDERING") {
        return None;
    }
    InputKind::of(Some(type_))
}

fn state(context: &mut ParseContext) -> Arc<State> {
    if let Some(state) = context.get_arc::<State>() {
        return state;
    }
    let state = State {
        tmp: TemporaryResources::new(),
        inner: Mutex::default(),
    };
    TempLimits::apply_to_resources(Some(&state.tmp), Some(context));
    context.set(Some(state));
    context.get_arc::<State>().expect("just set")
}

impl ParseHook for InferenceDispatcher {
    /// Resolves the request's selection at the top of the parse, so a
    /// misnamed binding fails the request rather than one embedded
    /// document.
    fn start(&self, _root: &mut Metadata, context: &mut ParseContext) -> Result<(), TikaError> {
        self.selected(context).map(|_| ())
    }

    fn wants(
        &self,
        type_: &MediaType,
        metadata: &Metadata,
        context: &mut ParseContext,
    ) -> Result<bool, TikaError> {
        match kind_of(type_, metadata) {
            Some(kind) => self.wants_input(kind, type_, context),
            None => Ok(false),
        }
    }

    fn offer(
        &self,
        type_: &MediaType,
        metadata: &mut Metadata,
        parent: Option<&Metadata>,
        bytes: &Path,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        match kind_of(type_, metadata) {
            Some(kind) => self.offer_unit(kind, type_, metadata, parent, bytes, -1, context),
            None => Ok(()),
        }
    }

    fn wants_pages(
        &self,
        render_type: &MediaType,
        _document: &Metadata,
        context: &mut ParseContext,
    ) -> Result<bool, TikaError> {
        self.wants_input(InputKind::Pages, render_type, context)
    }

    fn offer_page(
        &self,
        type_: &MediaType,
        document: &Metadata,
        parent: Option<&Metadata>,
        page: i32,
        bytes: &Path,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.offer_unit(
            InputKind::Pages,
            type_,
            document,
            parent,
            bytes,
            page,
            context,
        )
    }

    /// Runs the buffered units, or drops them when the parse failed: no
    /// engine call for a document nobody gets.
    fn end(
        &self,
        root: &mut Metadata,
        failed: bool,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if failed {
            self.discard(context);
            Ok(())
        } else {
            self.flush(root, context)
        }
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.inference.InferenceDispatcher"
    }
}
