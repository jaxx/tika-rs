// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.enricher.ContentEnrichers`: resolves
//! the content enricher for a media type.
//!
//! Call sites wrap the handler so the enricher cannot dump structure or
//! metadata into the caller's XHTML, resolve on the *detected* type, pass
//! the target's metadata (or a probe with its `Content-Type` and
//! `EMBEDDED_RESOURCE_TYPE` ahead of a render), and pass the caller's own
//! [`ParseContext`]: the recursion guard rides it.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use indexmap::IndexMap;

use crate::config::parse_context_config;
use crate::error::TikaError;
use crate::extractor::embedded_document_util;
use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::metadata::{Metadata, http_headers};
use crate::mime::MediaType;
use crate::parser::enricher::{
    CompositeContentEnricher, RecordedSizeCheck, TextRecognizerSelection,
};
use crate::parser::{ParseContext, ParseRecord, Parser};
use crate::sax::ContentHandler;
use crate::utils::parser_utils;

const LEGACY_OCR_PREFIX: &str = "ocr-";

/// `MIN_PIXELS`: below this in either dimension an image is a spacer, not
/// a picture; no engine sees it.
pub const MIN_PIXELS: i32 = 2;

/// One warning per key; keys are class names and engine sets, so bounded.
static WARNED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

fn warn_once(key: String) -> bool {
    WARNED.lock().unwrap_or_else(|e| e.into_inner()).insert(key)
}

/// `get(enrichers, mediaType, target, context)`: the enricher to invoke,
/// or `None`. A configured list is authoritative: every matching member
/// runs in order and an uncovered type gets nothing. With no list, the
/// [content enrichers](Parser::is_content_enricher) in the context's
/// parser are candidates and one runs, chosen as [`resolve`] chooses.
/// `None` while an enrichment is in progress in this context, so an
/// enricher cannot recurse, and for an image whose recorded size is under
/// [`MIN_PIXELS`].
pub fn get(
    enrichers: Option<&CompositeContentEnricher>,
    media_type: Option<&MediaType>,
    target: &Metadata,
    context: &ParseContext,
) -> Option<Arc<dyn Parser>> {
    if RecordedSizeCheck::too_small(target, MIN_PIXELS, MIN_PIXELS) {
        return None;
    }
    select(enrichers, media_type, context)
}

/// `suspend(context)`: suspends dispatch in this context until the
/// returned scope closes (or drops). Scopes nest; each restores the state
/// it found.
pub fn suspend(context: &mut ParseContext) -> Suspension {
    Suspension::new(context, false)
}

/// `suspendRecognizers(context)`: suspends text recognizers only:
/// [`get`] returns the annotators and [`has_text_recognizer`] is false. A
/// recognizer that declines this parse is still a recognizer.
pub fn suspend_recognizers(context: &mut ParseContext) -> Suspension {
    Suspension::new(context, true)
}

fn select(
    enrichers: Option<&CompositeContentEnricher>,
    media_type: Option<&MediaType>,
    context: &ParseContext,
) -> Option<Arc<dyn Parser>> {
    let media_type = media_type?;
    if is_active(context) || is_suspended(context) || is_disabled(context) {
        return None;
    }
    let annotators_only = is_recognizers_suspended(context);
    if let Some(enrichers) = enrichers {
        let matched: Vec<Arc<dyn Parser>> = enrichers
            .get_enrichers(media_type)
            .iter()
            .filter(|p| !annotators_only || is_annotator(p, enrichers.is_legacy_claimant(p)))
            .cloned()
            .collect();
        return match matched.len() {
            0 => None,
            1 => Some(GuardedEnricher::wrap(Arc::clone(&matched[0]), false)),
            _ => Some(GuardedEnricher::wrap(
                Arc::new(SequentialEnricher { delegates: matched }),
                true,
            )),
        };
    }
    let discovered = discover(media_type, context)?;
    if annotators_only && !is_annotator(&discovered.parser, discovered.legacy) {
        return None;
    }
    Some(GuardedEnricher::wrap(discovered.parser, false))
}

fn is_annotator(member: &Arc<dyn Parser>, legacy: bool) -> bool {
    !legacy && unwrap(member).as_text_recognizer().is_none()
}

/// Whether the engine under any decorators is a text recognizer that
/// recognizes for this context.
fn recognizes(member: &Arc<dyn Parser>, context: &ParseContext) -> Option<bool> {
    unwrap(member)
        .as_text_recognizer()
        .map(|r| r.recognizes_text(context))
}

/// `hasTextRecognizer(enrichers, mediaType, target, context)`: whether
/// the enricher [`get`] would return produces the document's text: a
/// [`TextRecognizer`](crate::parser::enricher::TextRecognizer) that recognizes for this context, or a legacy
/// `image/ocr-*` claimant. False while an enrichment is in progress.
/// `target` is not gated on its size: this is capability, not dispatch.
pub fn has_text_recognizer(
    enrichers: Option<&CompositeContentEnricher>,
    media_type: Option<&MediaType>,
    _target: &Metadata,
    context: &ParseContext,
) -> bool {
    let Some(media_type) = media_type else {
        return false;
    };
    if is_active(context)
        || is_suspended(context)
        || is_recognizers_suspended(context)
        || is_disabled(context)
    {
        return false;
    }
    if let Some(enrichers) = enrichers {
        return enrichers
            .get_enrichers(media_type)
            .iter()
            .any(|p| recognizes(p, context).unwrap_or_else(|| enrichers.is_legacy_claimant(p)));
    }
    let Some(discovered) = discover(media_type, context) else {
        return false;
    };
    discovered.legacy || recognizes(&discovered.parser, context) == Some(true)
}

/// `resolve(root)`: one enricher per type from the enrichers in a parser
/// tree: an engine outside a [default parser](Parser::is_default_parser)
/// beats one inside it, the last wins within a tier, and an entry's
/// include/exclude filters apply at every node. A collision within the
/// winning tier is logged once. Empty when the tree holds no enricher.
pub fn resolve(root: &Arc<dyn Parser>) -> CompositeContentEnricher {
    let found = walk_tree(root, &ParseContext::new());
    let mut winners = HashMap::new();
    let mut legacy: Vec<Arc<dyn Parser>> = Vec::new();
    // Java iterates a hash set; sorted here, which changes only the order
    // of the collision warnings
    let types: BTreeSet<&MediaType> = found.iter().flat_map(|f| &f.types).collect();
    let mut collisions: IndexMap<String, Collision<'_>> = IndexMap::new();
    for media_type in types {
        let tier = tier(media_type, &found);
        let winner = *tier.last().expect("a found type has a claimant");
        winners.insert(media_type.clone(), Arc::clone(&winner.member));
        if winner.legacy && !legacy.iter().any(|p| Arc::ptr_eq(p, &winner.member)) {
            legacy.push(Arc::clone(&winner.member));
        }
        if tier.len() > 1 {
            collisions
                .entry(names(&tier))
                .or_insert_with(|| Collision {
                    tier: tier.clone(),
                    winner,
                    types: BTreeSet::new(),
                })
                .types
                .insert(media_type.clone());
        }
    }
    for c in collisions.values() {
        warn_collision(&c.types, &c.tier, c.winner);
    }
    CompositeContentEnricher::resolved(winners, legacy)
}

/// `isEnricher(parser)`: the parser, under any decorators, is a content
/// enricher.
pub fn is_enricher(parser: &Arc<dyn Parser>) -> bool {
    unwrap(parser).is_content_enricher()
}

/// `asEnricher(parser)`: the engine under any decorators, if it is a
/// content enricher (ask it [`as_content_enricher`](Parser::as_content_enricher)).
pub fn as_enricher(parser: &Arc<dyn Parser>) -> Option<Arc<dyn Parser>> {
    let engine = unwrap(parser);
    engine.is_content_enricher().then_some(engine)
}

/// `asTextRecognizer(parser)`: the engine under any decorators, if it is
/// a text recognizer (ask it [`as_text_recognizer`](Parser::as_text_recognizer)).
pub fn as_text_recognizer(parser: &Arc<dyn Parser>) -> Option<Arc<dyn Parser>> {
    let engine = unwrap(parser);
    engine.as_text_recognizer().is_some().then_some(engine)
}

/// `isLegacyOcrType(mediaType)`: a retired `image/ocr-*` pseudo-type (any
/// top-level type, as Java).
pub fn is_legacy_ocr_type(media_type: &MediaType) -> bool {
    media_type.subtype().starts_with(LEGACY_OCR_PREFIX)
}

/// `stripLegacyOcrPrefix(mediaType)`: the real type behind a retired
/// pseudo-type (without its parameters, as Java); any other type
/// unchanged.
pub fn strip_legacy_ocr_prefix(media_type: &MediaType) -> MediaType {
    if !is_legacy_ocr_type(media_type) {
        return media_type.clone();
    }
    MediaType::new(
        media_type.type_(),
        &media_type.subtype()[LEGACY_OCR_PREFIX.len()..],
    )
}

pub(crate) fn warn_legacy_advertisement(engine: &dyn Parser) {
    let name = engine.class_name();
    if warn_once(format!("legacy:{name}")) {
        log::warn!(
            "{name} advertises retired image/ocr-* pseudo-types; it is treated as a text \
             recognizer for the real types until 5.0. Advertise the real types and \
             implement org.apache.tika.parser.enricher.TextRecognizer."
        );
    }
}

/// Invoked, not dispatched to: record it as the composite would.
fn record(enricher: &dyn Parser, metadata: &mut Metadata, context: &ParseContext) {
    let class_name = parser_utils::get_parser_classname(enricher);
    parser_utils::record_parser_details_by_name(&class_name, metadata);
    if let Some(record) = context.get::<ParseRecord>() {
        record.add_parser_class(&class_name);
    }
}

/// `isDisabled(context)`: the request switched the list off
/// (`{"text-recognizers": {"enabled": false}}`, or a
/// [`TextRecognizerSelection`] in the context). An unreadable selection
/// keeps recognizers on.
pub fn is_disabled(context: &ParseContext) -> bool {
    if let Some(selection) = context.get::<TextRecognizerSelection>() {
        return !selection.is_enabled();
    }
    match parse_context_config::get_config(
        Some(context),
        TextRecognizerSelection::NAME,
        Some(TextRecognizerSelection::default()),
    ) {
        Ok(selection) => !selection.unwrap_or_default().is_enabled(),
        Err(e) => {
            // the request's parse-context was validated before the parse
            log::warn!("invalid \"text-recognizers\" in parse-context; recognizers stay on: {e}");
            false
        }
    }
}

fn state(context: &ParseContext) -> Option<&ActiveEnrichment> {
    context.get::<ActiveEnrichment>()
}

fn is_active(context: &ParseContext) -> bool {
    state(context).is_some_and(|s| s.active.load(Ordering::SeqCst))
}

fn is_suspended(context: &ParseContext) -> bool {
    state(context).is_some_and(|s| s.suspended.load(Ordering::SeqCst))
}

fn is_recognizers_suspended(context: &ParseContext) -> bool {
    state(context).is_some_and(|s| s.recognizers_suspended.load(Ordering::SeqCst))
}

/// The context's dispatch state, put there if absent.
fn state_in(context: &mut ParseContext) -> Arc<ActiveEnrichment> {
    if let Some(found) = context.get_arc::<ActiveEnrichment>() {
        return found;
    }
    let state = Arc::new(ActiveEnrichment::default());
    context.set_arc(Some(Arc::clone(&state)));
    state
}

/// `ContentEnrichers.Suspension`: the scope of a [`suspend`] or
/// [`suspend_recognizers`]; closing it, or dropping it, restores the state
/// it found.
#[derive(Debug)]
pub struct Suspension {
    state: Arc<ActiveEnrichment>,
    was_suspended: bool,
    were_recognizers_suspended: bool,
}

impl Suspension {
    fn new(context: &mut ParseContext, recognizers_only: bool) -> Self {
        let state = state_in(context);
        let was_suspended = state.suspended.load(Ordering::SeqCst);
        let were_recognizers_suspended = state.recognizers_suspended.load(Ordering::SeqCst);
        if recognizers_only {
            state.recognizers_suspended.store(true, Ordering::SeqCst);
        } else {
            state.suspended.store(true, Ordering::SeqCst);
        }
        Suspension {
            state,
            was_suspended,
            were_recognizers_suspended,
        }
    }

    /// `close()`.
    pub fn close(self) {}
}

impl Drop for Suspension {
    fn drop(&mut self) {
        self.state
            .suspended
            .store(self.was_suspended, Ordering::SeqCst);
        self.state
            .recognizers_suspended
            .store(self.were_recognizers_suspended, Ordering::SeqCst);
    }
}

/// The parser under any decorators.
pub(crate) fn unwrap(parser: &Arc<dyn Parser>) -> Arc<dyn Parser> {
    let mut parser = Arc::clone(parser);
    while let Some(inner) = parser.wrapped_parser() {
        parser = inner;
    }
    parser
}

struct Candidate {
    parser: Arc<dyn Parser>,
    legacy: bool,
}

/// An enricher in the tree, with the real types it may enrich after every
/// filter.
struct Found {
    member: Arc<dyn Parser>,
    in_default: bool,
    legacy: bool,
    types: HashSet<MediaType>,
}

struct Collision<'a> {
    tier: Vec<&'a Found>,
    winner: &'a Found,
    types: BTreeSet<MediaType>,
}

fn discover(media_type: &MediaType, context: &ParseContext) -> Option<Candidate> {
    let root = embedded_document_util::get_stateless_parser(context)?;
    let base_type = media_type.base_type();
    let found = walk_tree(&root, context);
    let tier = tier(&base_type, &found);
    let winner = *tier.last()?;
    if tier.len() > 1 {
        warn_collision(&BTreeSet::from([base_type]), &tier, winner);
    }
    Some(Candidate {
        parser: Arc::clone(&winner.member),
        legacy: winner.legacy,
    })
}

/// The winning tier for a type: configured members if any claim it, else
/// discovered ones.
fn tier<'a>(media_type: &MediaType, found: &'a [Found]) -> Vec<&'a Found> {
    let (discovered, configured): (Vec<&Found>, Vec<&Found>) = found
        .iter()
        .filter(|f| f.types.contains(media_type))
        .partition(|f| f.in_default);
    if configured.is_empty() {
        discovered
    } else {
        configured
    }
}

/// A decorated entry on the way down, whose filters apply below it.
type Filter = (Arc<dyn Parser>, Arc<dyn Parser>);

fn walk_tree(root: &Arc<dyn Parser>, context: &ParseContext) -> Vec<Found> {
    let mut found = Vec::new();
    walk(root, context, false, &[], &mut found);
    found
}

fn walk(
    parser: &Arc<dyn Parser>,
    context: &ParseContext,
    in_default: bool,
    filters: &[Filter],
    found: &mut Vec<Found>,
) {
    let engine = unwrap(parser);
    let mut here = filters.to_vec();
    if !Arc::ptr_eq(parser, &engine) {
        here.push((Arc::clone(parser), Arc::clone(&engine)));
    }
    if let Some(children) = engine.component_parsers() {
        let in_default = in_default || engine.is_default_parser();
        for child in &children {
            walk(child, context, in_default, &here, found);
        }
        return;
    }
    let passes = |t: &MediaType| {
        here.iter()
            .all(|(decorated, engine)| !filtered_out(decorated, engine, t, context))
    };
    let enricher = engine.is_content_enricher();
    let mut types = HashSet::new();
    let mut legacy_advertised = false;
    for advertised in engine.get_supported_types(context) {
        if is_legacy_ocr_type(&advertised) {
            legacy_advertised = true;
        } else if !enricher {
            continue;
        }
        let media_type = strip_legacy_ocr_prefix(&advertised.base_type());
        if passes(&media_type) {
            types.insert(media_type);
        }
    }
    if legacy_advertised {
        warn_legacy_advertisement(&*engine);
    }
    if !types.is_empty() {
        found.push(Found {
            member: Arc::clone(parser),
            in_default,
            legacy: !enricher,
            types,
        });
    }
}

/// Whether the entry's decorators drop this type. A mime filter is asked
/// directly (a real-type filter cannot name a legacy engine's
/// pseudo-type); any other decorator counts by what it removes from the
/// engine's own view.
fn filtered_out(
    decorated: &Arc<dyn Parser>,
    engine: &Arc<dyn Parser>,
    media_type: &MediaType,
    context: &ParseContext,
) -> bool {
    let mut exact = false;
    let mut p = Arc::clone(decorated);
    while let Some(inner) = p.wrapped_parser() {
        if let Some(f) = p.as_mime_filtering_decorator() {
            exact = true;
            let include = f.get_include_types();
            if f.get_exclude_types().contains(media_type)
                || (!include.is_empty() && !include.contains(media_type))
            {
                return true;
            }
        }
        p = inner;
    }
    !exact
        && engine.get_supported_types(context).contains(media_type)
        && !decorated.get_supported_types(context).contains(media_type)
}

fn names(tier: &[&Found]) -> String {
    tier.iter()
        .map(|f| unwrap(&f.member).class_name())
        .collect::<Vec<_>>()
        .join(", ")
}

fn warn_collision(types: &BTreeSet<MediaType>, tier: &[&Found], winner: &Found) {
    let names = names(tier);
    if warn_once(format!("collision:{names}")) {
        let types: Vec<String> = types.iter().map(ToString::to_string).collect();
        log::warn!(
            "Several text recognizers claim [{}]: [{names}]; {} is used. Name one in \
             \"text-recognizers\" to choose.",
            types.join(", "),
            unwrap(&winner.member).class_name()
        );
    }
}

/// Java's `catch (SecurityException | TikaTimeoutException | SAXException)`
/// and `catch (RuntimeException)`: failures that abort the chain. The rest
/// (`IOException | TikaException`) are kept for the end.
fn aborts(e: &TikaError) -> bool {
    matches!(e, TikaError::Timeout { .. })
        || e.is_sax_exception()
        || !(e.is_io_exception() || e.is_tika_exception())
}

/// `SequentialEnricher`: runs each enricher in config order, best-effort:
/// the first failure is returned once the chain completes. Timeouts, SAX
/// failures (write limits included) and runtime failures (panics too)
/// abort at once. Java attaches the other failures as suppressed; they are
/// logged.
struct SequentialEnricher {
    delegates: Vec<Arc<dyn Parser>>,
}

impl SequentialEnricher {
    fn parse_one(
        delegate: &dyn Parser,
        path: &Path,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        // each delegate gets the bytes from the start
        let mut fresh = TikaInputStream::from_path(path)?;
        let result = delegate.parse(&mut fresh, handler, metadata, context);
        // try-with-resources: a close failure is suppressed by a parse failure
        let closed = fresh.close();
        result?;
        Ok(closed?)
    }
}

fn log_suppressed(e: &TikaError) {
    log::debug!("suppressed enricher failure: {e}");
}

impl Parser for SequentialEnricher {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.delegates[0].get_supported_types(context)
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        // getPath() spools once at most
        let path = tis.get_path()?;
        let mut first: Option<TikaError> = None;
        for delegate in &self.delegates {
            record(&**delegate, metadata, context);
            let result = catch_unwind(AssertUnwindSafe(|| {
                Self::parse_one(&**delegate, &path, handler, metadata, context)
            }));
            match result {
                Ok(Ok(())) => {}
                Ok(Err(e)) if aborts(&e) => {
                    if let Some(f) = &first {
                        log_suppressed(f);
                    }
                    return Err(e);
                }
                Ok(Err(e)) => match &first {
                    None => first = Some(e),
                    Some(_) => log_suppressed(&e),
                },
                Err(panic) => {
                    if let Some(f) = &first {
                        log_suppressed(f);
                    }
                    resume_unwind(panic);
                }
            }
        }
        first.map_or(Ok(()), Err)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.enricher.ContentEnrichers$SequentialEnricher"
    }
}

/// `ActiveEnrichment`: per-parse dispatch state, in the context.
#[derive(Debug, Default)]
struct ActiveEnrichment {
    active: AtomicBool,
    suspended: AtomicBool,
    recognizers_suspended: AtomicBool,
}

/// `GuardedEnricher`: marks enrichment in progress so [`get`] refuses
/// re-entry, and restores `Content-Type`: an enricher derives content, it
/// does not re-type the document.
struct GuardedEnricher {
    delegate: Arc<dyn Parser>,
    /// `delegate instanceof SequentialEnricher`: the chain records each
    /// member itself
    sequential: bool,
}

impl GuardedEnricher {
    fn wrap(delegate: Arc<dyn Parser>, sequential: bool) -> Arc<dyn Parser> {
        Arc::new(GuardedEnricher {
            delegate,
            sequential,
        })
    }
}

impl Parser for GuardedEnricher {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.delegate.get_supported_types(context)
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let active = state_in(context);
        // the image parser learns the size after dispatch: gate again
        if RecordedSizeCheck::too_small(metadata, MIN_PIXELS, MIN_PIXELS) {
            return Ok(());
        }
        let content_type_key = &*http_headers::CONTENT_TYPE;
        let content_type = metadata.get(content_type_key).map(str::to_string);
        if !self.sequential {
            record(&*self.delegate, metadata, context);
        }
        // restore, don't clear: a nested call must not lift the outer guard
        let was_active = active.active.swap(true, Ordering::SeqCst);
        let result = catch_unwind(AssertUnwindSafe(|| {
            self.delegate.parse(tis, handler, metadata, context)
        }));
        // finally
        active.active.store(was_active, Ordering::SeqCst);
        match &content_type {
            None => metadata.remove(content_type_key),
            Some(t) => metadata.set(content_type_key, t.as_str()),
        }
        result.unwrap_or_else(|panic| resume_unwind(panic))
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.enricher.ContentEnrichers$GuardedEnricher"
    }
}
