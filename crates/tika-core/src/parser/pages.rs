// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.pages`: `PagesConfig` (with `Ocr`,
//! `Auto`, `Emit`, `OperatorPages`) and `TextPolicy`.
//!
//! What a parser does with a document's pages when it has to render them:
//! how it renders (`render`), where a page's text comes from (`text`), the
//! recognizer budget and verdict (`ocr`), what is released to inference
//! bindings (`inference`), and whether renders are emitted as embedded
//! documents (`emit`). Every field is optional so an instance can be an
//! overlay; [`PagesConfig::resolve`] folds the layers onto
//! [`PagesConfig::defaults`].
//!
//! Setters panic on an invalid value (Java: `IllegalArgumentException`).
//! Java's `render()`/`ocr()`/`emit()`/`auto()` (the overlay, created if
//! unset) are `render_mut()` and so on.

use indexmap::IndexSet;

use crate::config::parse_context_config;
use crate::error::TikaError;
use crate::metadata::tika_core_properties::EmbeddedResourceType;
use crate::metadata::{Metadata, tika_core_properties};
use crate::parser::inference::InputKind;
use crate::parser::{ParseContext, ParseRecord};
use crate::renderer::RenderSettings;

/// `TextPolicy`: where a page's text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextPolicy {
    /// The document's own text only; never OCR.
    Extract,
    /// The document's own text, OCR where the verdict says the page needs it.
    Auto,
    /// Both, every page.
    ExtractAndOcr,
    /// OCR only; the document's own text is not read.
    Ocr,
    /// No text from any source; pages are still rendered.
    None,
}

impl TextPolicy {
    /// `ocrs()`: whether a page may be offered to a text recognizer.
    pub fn ocrs(self) -> bool {
        matches!(
            self,
            TextPolicy::Auto | TextPolicy::Ocr | TextPolicy::ExtractAndOcr
        )
    }
}

/// `PagesConfig.OperatorPages`: the operator's top-level `"pages"` (config
/// plus preset; `None` when neither sets one), which a request's own block
/// replaces; set on the context by the pipes worker.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OperatorPages(pub Option<PagesConfig>);

/// `PagesConfig`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PagesConfig {
    render: Option<RenderSettings>,
    text: Option<TextPolicy>,
    ocr: Option<Ocr>,
    inference: Option<Vec<InputKind>>,
    emit: Option<Emit>,
}

fn over_render(base: &Option<RenderSettings>, overlay: &RenderSettings) -> RenderSettings {
    match base {
        None => overlay.copy(),
        Some(b) => b.over(Some(overlay)),
    }
}

impl PagesConfig {
    /// `KEY`: the context and component config key.
    pub const KEY: &'static str = "pages";

    /// `new PagesConfig()`: no field set.
    pub fn new() -> Self {
        Self::default()
    }

    /// `defaults()`: every field set: default render, `Auto`, no OCR budget,
    /// `Text` released, nothing emitted.
    pub fn defaults() -> Self {
        PagesConfig {
            render: Some(RenderSettings::defaults()),
            text: Some(TextPolicy::Auto),
            ocr: Some(Ocr::defaults()),
            inference: Some(vec![InputKind::Text]),
            emit: Some(Emit::defaults()),
        }
    }

    /// `resolve(context, overlays...)`: the defaults, the context's
    /// `"pages"` (a `PagesConfig` set on the context by type; JSON for it is
    /// an error without a config reader, see [`parse_context_config`]), then
    /// each overlay in order.
    pub fn resolve(
        context: Option<&ParseContext>,
        overlays: &[Option<&PagesConfig>],
    ) -> Result<PagesConfig, TikaError> {
        let top = parse_context_config::get_config::<PagesConfig>(context, Self::KEY, None)?;
        let mut effective = Self::defaults().over(top.as_ref());
        for overlay in overlays {
            effective = effective.over(*overlay);
        }
        Ok(effective)
    }

    /// `resolve(context, componentName, operatorOverlay, localOverlay)`: as
    /// [`resolve`](Self::resolve) with the parser's operator overlay and its
    /// per-parse overlay. In the pipes worker (where [`OperatorPages`] is
    /// set), when the context's `"pages"` or the parser's `component_name`
    /// config is untrusted request JSON, the render limits may tighten the
    /// operator's but not loosen them.
    pub fn resolve_for(
        context: Option<&ParseContext>,
        component_name: &str,
        operator_overlay: Option<&PagesConfig>,
        local_overlay: Option<&PagesConfig>,
    ) -> Result<PagesConfig, TikaError> {
        let effective = Self::resolve(context, &[operator_overlay, local_overlay])?;
        let Some(context) = context else {
            return Ok(effective);
        };
        let Some(operator) = context.get::<OperatorPages>() else {
            return Ok(effective);
        };
        if !(from_request(context, Self::KEY) || from_request(context, component_name)) {
            return Ok(effective);
        }
        let ceiling = Self::defaults()
            .over(operator.0.as_ref())
            .over(operator_overlay);
        Ok(effective.tightened_to(&ceiling))
    }

    /// `tightenedTo(ceiling)`: this effective block with its render and
    /// emitted-render limits reduced to `ceiling`'s where looser; an equal
    /// copy when none is.
    fn tightened_to(&self, ceiling: &PagesConfig) -> PagesConfig {
        let render = self.render.as_ref().expect("an effective block");
        let tight_render = render.tightened_to(ceiling.render.as_ref().expect("a ceiling"));
        let emitted = tight_render.over(self.emit.as_ref().and_then(|e| e.render.as_ref()));
        let tight_emitted = emitted.tightened_to(&ceiling.emitted_render());
        // Java compares identities: tightenedTo returns its receiver exactly
        // when nothing is looser, so equal values mean the same here
        if tight_render == *render && tight_emitted == emitted {
            return self.clone();
        }
        let mut result = self.over(None);
        result.render = Some(tight_render);
        if tight_emitted != emitted {
            let mut emit = self.emit.as_ref().map(Emit::copy).unwrap_or_default();
            emit.render = Some(tight_emitted);
            result.emit = Some(emit);
        }
        result
    }

    /// `over(overlay)`: a copy with every set field of `overlay` applied
    /// (nested blocks per field).
    pub fn over(&self, overlay: Option<&PagesConfig>) -> PagesConfig {
        let mut result = self.clone();
        let Some(o) = overlay else {
            return result;
        };
        if let Some(r) = &o.render {
            result.render = Some(over_render(&self.render, r));
        }
        if let Some(t) = o.text {
            result.text = Some(t);
        }
        if let Some(ocr) = &o.ocr {
            result.ocr = Some(match &self.ocr {
                None => ocr.copy(),
                Some(mine) => mine.over(Some(ocr)),
            });
        }
        if let Some(i) = &o.inference {
            result.inference = Some(i.clone());
        }
        if let Some(e) = &o.emit {
            result.emit = Some(match &self.emit {
                None => e.copy(),
                Some(mine) => mine.over(Some(e)),
            });
        }
        result
    }

    /// `emittedRender()`: `render` with `emit.render` applied. Panics when
    /// `render` is unset (Java: `NullPointerException`).
    pub fn emitted_render(&self) -> RenderSettings {
        self.render
            .as_ref()
            .expect("render is set")
            .over(self.emit.as_ref().and_then(|e| e.render.as_ref()))
    }

    /// `emitsSameImage()`: whether emitted renders are the image OCR and
    /// inference see.
    pub fn emits_same_image(&self) -> bool {
        Some(&self.emitted_render()) == self.render.as_ref()
    }

    pub fn get_render(&self) -> Option<&RenderSettings> {
        self.render.as_ref()
    }

    pub fn set_render(&mut self, render: Option<RenderSettings>) {
        self.render = render;
    }

    /// Java `render()`: the render overlay, created if unset.
    pub fn render_mut(&mut self) -> &mut RenderSettings {
        self.render.get_or_insert_with(RenderSettings::new)
    }

    pub fn get_text(&self) -> Option<TextPolicy> {
        self.text
    }

    pub fn set_text(&mut self, text: Option<TextPolicy>) {
        self.text = text;
    }

    pub fn get_ocr(&self) -> Option<&Ocr> {
        self.ocr.as_ref()
    }

    pub fn set_ocr(&mut self, ocr: Option<Ocr>) {
        self.ocr = ocr;
    }

    /// Java `ocr()`: the OCR overlay, created if unset.
    pub fn ocr_mut(&mut self) -> &mut Ocr {
        self.ocr.get_or_insert_with(Ocr::default)
    }

    pub fn get_inference(&self) -> Option<&[InputKind]> {
        self.inference.as_deref()
    }

    /// `setInference`: `Text`, `Pages`, or both.
    pub fn set_inference(&mut self, inference: Option<Vec<InputKind>>) {
        if let Some(kinds) = &inference {
            for kind in kinds {
                assert!(
                    matches!(kind, InputKind::Text | InputKind::Pages),
                    "pages.inference takes TEXT and PAGES, got: {kind}"
                );
            }
        }
        self.inference = inference;
    }

    pub fn get_emit(&self) -> Option<&Emit> {
        self.emit.as_ref()
    }

    pub fn set_emit(&mut self, emit: Option<Emit>) {
        self.emit = emit;
    }

    /// Java `emit()`: the emit overlay, created if unset.
    pub fn emit_mut(&mut self) -> &mut Emit {
        self.emit.get_or_insert_with(Emit::default)
    }
}

fn from_request(context: &ParseContext, key: &str) -> bool {
    context
        .get_json_config(key)
        .is_some_and(|json| !json.is_trusted())
}

/// `PagesConfig.Ocr`: how many pages may be OCR'd, how `Auto` decides.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ocr {
    max_pages: Option<i32>,
    auto: Option<Auto>,
}

impl Ocr {
    pub fn defaults() -> Self {
        Ocr {
            max_pages: Some(-1),
            auto: Some(Auto::defaults()),
        }
    }

    pub fn over(&self, overlay: Option<&Ocr>) -> Ocr {
        let mut result = self.copy();
        let Some(o) = overlay else {
            return result;
        };
        if let Some(m) = o.max_pages {
            result.max_pages = Some(m);
        }
        if let Some(a) = &o.auto {
            result.auto = Some(match &self.auto {
                None => a.copy(),
                Some(mine) => mine.over(Some(a)),
            });
        }
        result
    }

    /// `copy()`: a deep copy.
    pub fn copy(&self) -> Ocr {
        self.clone()
    }

    pub fn get_max_pages(&self) -> Option<i32> {
        self.max_pages
    }

    /// Pages of one document that may be OCR'd, from the first; `-1` for no
    /// limit.
    pub fn set_max_pages(&mut self, max_pages: Option<i32>) {
        if let Some(m) = max_pages {
            assert!(
                m >= 1 || m == -1,
                "ocr.maxPages must be -1 (no limit) or at least 1, got: {m}"
            );
        }
        self.max_pages = max_pages;
    }

    pub fn get_auto(&self) -> Option<&Auto> {
        self.auto.as_ref()
    }

    pub fn set_auto(&mut self, auto: Option<Auto>) {
        self.auto = auto;
    }

    /// Java `auto()`: the verdict overlay, created if unset.
    pub fn auto_mut(&mut self) -> &mut Auto {
        self.auto.get_or_insert_with(Auto::default)
    }
}

/// `PagesConfig.Auto`: when `TextPolicy::Auto` sends a page to OCR: too
/// few characters, or too many glyphs without a Unicode mapping.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Auto {
    unmapped_unicode_chars_per_page: Option<f32>,
    total_chars_per_page: Option<i32>,
}

impl Auto {
    pub fn defaults() -> Self {
        Auto {
            unmapped_unicode_chars_per_page: Some(10.0),
            total_chars_per_page: Some(10),
        }
    }

    pub fn over(&self, overlay: Option<&Auto>) -> Auto {
        let mut result = self.copy();
        if let Some(o) = overlay {
            if let Some(u) = o.unmapped_unicode_chars_per_page {
                result.unmapped_unicode_chars_per_page = Some(u);
            }
            if let Some(t) = o.total_chars_per_page {
                result.total_chars_per_page = Some(t);
            }
        }
        result
    }

    pub fn copy(&self) -> Auto {
        self.clone()
    }

    pub fn get_unmapped_unicode_chars_per_page(&self) -> Option<f32> {
        self.unmapped_unicode_chars_per_page
    }

    /// A count when 1 or more, a fraction of the page's characters below 1.
    pub fn set_unmapped_unicode_chars_per_page(&mut self, value: Option<f32>) {
        self.unmapped_unicode_chars_per_page = value;
    }

    pub fn get_total_chars_per_page(&self) -> Option<i32> {
        self.total_chars_per_page
    }

    /// A page with fewer characters than this is sent to OCR.
    pub fn set_total_chars_per_page(&mut self, value: Option<i32>) {
        self.total_chars_per_page = value;
    }
}

/// `PagesConfig.Emit`: whether, and for which documents, renders are
/// emitted as `RENDERING` embedded documents.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Emit {
    enabled: Option<bool>,
    max_pages: Option<i32>,
    max_depth: Option<i32>,
    resource_types: Option<IndexSet<String>>,
    render: Option<RenderSettings>,
}

impl Emit {
    pub fn defaults() -> Self {
        Emit {
            enabled: Some(false),
            max_pages: Some(-1),
            max_depth: Some(-1),
            resource_types: Some(IndexSet::new()),
            render: Some(RenderSettings::new()),
        }
    }

    pub fn over(&self, overlay: Option<&Emit>) -> Emit {
        let mut result = self.copy();
        let Some(o) = overlay else {
            return result;
        };
        if let Some(e) = o.enabled {
            result.enabled = Some(e);
        }
        if let Some(m) = o.max_pages {
            result.max_pages = Some(m);
        }
        if let Some(d) = o.max_depth {
            result.max_depth = Some(d);
        }
        if let Some(t) = &o.resource_types {
            result.resource_types = Some(t.clone());
        }
        if let Some(r) = &o.render {
            result.render = Some(over_render(&self.render, r));
        }
        result
    }

    pub fn copy(&self) -> Emit {
        self.clone()
    }

    /// `applies(metadata, context)`: on, no deeper than `max_depth` (the
    /// extractor's embedding depth: 0 for the top-level document), and the
    /// document's `tk:embedded-resource-type` listed when the list is not
    /// empty. A top-level document has no resource type, so a non-empty
    /// list never matches it.
    pub fn applies(&self, metadata: &Metadata, context: Option<&ParseContext>) -> bool {
        if self.enabled != Some(true) {
            return false;
        }
        let depth = context
            .and_then(|c| c.get::<ParseRecord>())
            .map_or(0, ParseRecord::get_embedded_depth);
        if !self.within_depth(depth) {
            return false;
        }
        match &self.resource_types {
            None => true,
            Some(types) if types.is_empty() => true,
            Some(types) => metadata
                .get(&tika_core_properties::EMBEDDED_RESOURCE_TYPE)
                .is_some_and(|t| types.contains(t)),
        }
    }

    /// `withinDepth(depth)`: 0 is the top-level document.
    pub fn within_depth(&self, depth: i32) -> bool {
        match self.max_depth {
            None => true,
            Some(m) => m < 0 || depth <= m,
        }
    }

    /// `withinBudget(page)`: the 1-based page is within `max_pages`.
    pub fn within_budget(&self, page: i32) -> bool {
        match self.max_pages {
            None => true,
            Some(m) => m < 1 || page <= m,
        }
    }

    pub fn get_enabled(&self) -> Option<bool> {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: Option<bool>) {
        self.enabled = enabled;
    }

    pub fn get_max_pages(&self) -> Option<i32> {
        self.max_pages
    }

    /// Pages of one document emitted, from the first; `-1` for no limit.
    pub fn set_max_pages(&mut self, max_pages: Option<i32>) {
        if let Some(m) = max_pages {
            assert!(
                m >= 1 || m == -1,
                "emit.maxPages must be -1 (no limit) or at least 1, got: {m}"
            );
        }
        self.max_pages = max_pages;
    }

    pub fn get_max_depth(&self) -> Option<i32> {
        self.max_depth
    }

    /// Deepest document whose renders are emitted: 0 for the top-level
    /// document only, 1 to include its attachments; `-1` for any.
    pub fn set_max_depth(&mut self, max_depth: Option<i32>) {
        if let Some(d) = max_depth {
            assert!(
                d >= -1,
                "emit.maxDepth must be -1 (any depth) or at least 0, got: {d}"
            );
        }
        self.max_depth = max_depth;
    }

    pub fn get_resource_types(&self) -> Option<&IndexSet<String>> {
        self.resource_types.as_ref()
    }

    /// Emit only for embedded documents of these `tk:embedded-resource-type`s
    /// (e.g. `THUMBNAIL`, any case); empty for every document. An unknown
    /// name panics, since a typo would silently disable emission.
    pub fn set_resource_types<S: AsRef<str>>(
        &mut self,
        resource_types: Option<impl IntoIterator<Item = S>>,
    ) {
        self.resource_types = resource_types.map(|types| {
            types
                .into_iter()
                .map(|t| {
                    let t = t.as_ref();
                    match EmbeddedResourceType::value_of(&t.to_uppercase()) {
                        Some(kind) => kind.to_string(),
                        None => {
                            panic!("emit.resourceTypes: \"{t}\" is not a tk:embedded-resource-type")
                        }
                    }
                })
                .collect()
        });
    }

    pub fn get_render(&self) -> Option<&RenderSettings> {
        self.render.as_ref()
    }

    /// Overlay on `pages.render` for emitted renders only.
    pub fn set_render(&mut self, render: Option<RenderSettings>) {
        self.render = render;
    }

    /// Java `render()`: the emitted-render overlay, created if unset.
    pub fn render_mut(&mut self) -> &mut RenderSettings {
        self.render.get_or_insert_with(RenderSettings::new)
    }
}
