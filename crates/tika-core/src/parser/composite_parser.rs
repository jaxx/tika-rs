// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.CompositeParser`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::config::{ParseTimeout, TempLimits};
use crate::error::{TikaError, throw_if_write_limit_reached};
use crate::io::{TaggedIoError, TikaInputStream};
use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::mime::{MediaType, MediaTypeRegistry};
use crate::parser::{EmptyParser, ParseContext, ParseRecord, Parser, ParserDecorator, is_enricher};
use crate::sax::{ContentHandler, TaggedContentHandler, throw_if_tagged_by};
use crate::utils::exception_utils;
use crate::utils::parser_utils::{get_parser_classname, record_parser_details_by_name};

/// A media type → parser map.
pub type ParserMap = HashMap<MediaType, Arc<dyn Parser>>;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// `ParserMapCache`: each composite's type map, built once per parse
/// context (keyed by the composite's identity).
#[derive(Default)]
struct ParserMapCache {
    maps: Mutex<HashMap<u64, Arc<ParserMap>>>,
}

impl fmt::Debug for ParserMapCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParserMapCache").finish_non_exhaustive()
    }
}

/// A composite's registry: a snapshot shared with its copies.
type Registry = Arc<MediaTypeRegistry>;

/// Dispatches each document to the parser registered for its
/// `Content-Type` (or the override), walking up the type hierarchy, else
/// to the fallback ([`EmptyParser`]). Records the parsers used and, at the
/// outermost level, what the [`ParseRecord`] collected.
pub struct CompositeParser {
    /// Identity, for the per-context map cache (Java's `IdentityHashMap`).
    id: u64,
    registry: Registry,
    parsers: Vec<Arc<dyn Parser>>,
    fallback: Arc<dyn Parser>,
    /// `DefaultParser.getParsers`: enrichers never dispatched to.
    skip_enrichers: bool,
}

impl Clone for CompositeParser {
    /// A copy with its own identity (and so its own cached type map).
    fn clone(&self) -> Self {
        CompositeParser {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            registry: self.registry.clone(),
            parsers: self.parsers.clone(),
            fallback: Arc::clone(&self.fallback),
            skip_enrichers: self.skip_enrichers,
        }
    }
}

impl fmt::Debug for CompositeParser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CompositeParser")
            .field(
                "parsers",
                &self
                    .parsers
                    .iter()
                    .map(|p| p.class_name())
                    .collect::<Vec<_>>(),
            )
            .field("fallback", &self.fallback.class_name())
            .finish_non_exhaustive()
    }
}

impl Default for CompositeParser {
    /// `new CompositeParser()`: an empty registry, no parsers.
    fn default() -> Self {
        CompositeParser::new(MediaTypeRegistry::new(), Vec::new())
    }
}

impl CompositeParser {
    /// `new CompositeParser(registry, parsers)`.
    pub fn new(registry: MediaTypeRegistry, parsers: Vec<Arc<dyn Parser>>) -> Self {
        Self::with_exclusions(registry, parsers, &[])
    }

    /// `new CompositeParser(registry, parsers, excludeParsers)`: drops the
    /// parsers whose [`class_name`](Parser::class_name) is listed (Java
    /// also drops subclasses).
    pub fn with_exclusions(
        registry: MediaTypeRegistry,
        parsers: Vec<Arc<dyn Parser>>,
        exclude_parsers: &[&str],
    ) -> Self {
        Self::build(Arc::new(registry), parsers, exclude_parsers)
    }

    /// `new CompositeParser(MediaTypeRegistry.getDefaultRegistry(), parsers)`:
    /// a snapshot of the default registry (Java holds the shared one).
    pub fn with_default_registry(parsers: Vec<Arc<dyn Parser>>) -> Self {
        Self::build(
            Arc::new(MediaTypeRegistry::get_default_registry().clone()),
            parsers,
            &[],
        )
    }

    fn build(registry: Registry, parsers: Vec<Arc<dyn Parser>>, exclude_parsers: &[&str]) -> Self {
        let parsers = parsers
            .into_iter()
            .filter(|p| !exclude_parsers.contains(&p.class_name()))
            .collect();
        CompositeParser {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            registry,
            parsers,
            fallback: Arc::new(EmptyParser),
            skip_enrichers: false,
        }
    }

    /// `new CompositeParser(compositeParser)`: a composite over that one,
    /// with its registry.
    pub fn wrapping(composite: Arc<CompositeParser>) -> Self {
        let registry = composite.registry.clone();
        Self::build(registry, vec![composite], &[])
    }

    /// `getParsers(context)`: type → parser, a later parser winning a type
    /// over an earlier one, except that an enricher only fills types no
    /// other parser claims.
    pub fn get_parsers(&self, context: &ParseContext) -> ParserMap {
        if self.skip_enrichers {
            let all: Vec<_> = self
                .parsers
                .iter()
                .filter(|p| !is_enricher(&***p))
                .cloned()
                .collect();
            return self.build_parser_map(&all, context);
        }
        self.build_parser_map(&self.parsers, context)
    }

    /// For `DefaultParser`: leave enrichers out of the type map.
    pub(crate) fn set_skip_enrichers(&mut self, skip: bool) {
        self.skip_enrichers = skip;
    }

    /// `buildParserMap(candidates, context)`.
    pub fn build_parser_map(
        &self,
        candidates: &[Arc<dyn Parser>],
        context: &ParseContext,
    ) -> ParserMap {
        let mut map = ParserMap::new();
        let mut parser_claimed = HashSet::new();
        for parser in candidates {
            let enricher = is_enricher(&**parser);
            for type_ in parser.get_supported_types(context) {
                let canonical = self.registry.normalize(&type_);
                if enricher && parser_claimed.contains(&canonical) {
                    continue;
                }
                if !enricher {
                    parser_claimed.insert(canonical.clone());
                }
                map.insert(canonical, Arc::clone(parser));
            }
        }
        map
    }

    /// `findDuplicateParsers(context)`: the types more than one parser
    /// claims, each with its parsers in order.
    pub fn find_duplicate_parsers(
        &self,
        context: &ParseContext,
    ) -> HashMap<MediaType, Vec<Arc<dyn Parser>>> {
        let mut types: HashMap<MediaType, Arc<dyn Parser>> = HashMap::new();
        let mut duplicates: HashMap<MediaType, Vec<Arc<dyn Parser>>> = HashMap::new();
        for parser in &self.parsers {
            for type_ in parser.get_supported_types(context) {
                let canonical = self.registry.normalize(&type_);
                match types.get(&canonical) {
                    Some(first) => duplicates
                        .entry(canonical)
                        .or_insert_with(|| vec![Arc::clone(first)])
                        .push(Arc::clone(parser)),
                    None => {
                        types.insert(canonical, Arc::clone(parser));
                    }
                }
            }
        }
        duplicates
    }

    pub fn get_media_type_registry(&self) -> &MediaTypeRegistry {
        &self.registry
    }

    pub fn set_media_type_registry(&mut self, registry: MediaTypeRegistry) {
        self.registry = Arc::new(registry);
    }

    /// `getAllComponentParsers()`.
    pub fn get_all_component_parsers(&self) -> &[Arc<dyn Parser>] {
        &self.parsers
    }

    /// `setParsers(map)`: one parser per entry, limited to its type.
    pub fn set_parsers(&mut self, parsers: ParserMap) {
        self.parsers = parsers
            .into_iter()
            .map(|(type_, parser)| ParserDecorator::with_types(parser, BTreeSet::from([type_])))
            .collect();
    }

    pub fn get_fallback(&self) -> &Arc<dyn Parser> {
        &self.fallback
    }

    pub fn set_fallback(&mut self, fallback: Arc<dyn Parser>) {
        self.fallback = fallback;
    }

    /// The type map, built once per context.
    fn get_parsers_cached(&self, context: &mut ParseContext) -> Arc<ParserMap> {
        if context.get::<ParserMapCache>().is_none() {
            context.set(Some(ParserMapCache::default()));
        }
        if let Some(map) = context.get::<ParserMapCache>().and_then(|c| {
            c.maps
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get(&self.id)
                .cloned()
        }) {
            return map;
        }
        let map = Arc::new(self.get_parsers(context));
        if let Some(cache) = context.get::<ParserMapCache>() {
            cache
                .maps
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(self.id, Arc::clone(&map));
        }
        map
    }

    /// `getParser(metadata, context)`: the parser for the document's
    /// override or `Content-Type`, trying supertypes, else the fallback.
    pub fn get_parser(&self, metadata: &Metadata, context: &mut ParseContext) -> Arc<dyn Parser> {
        let map = self.get_parsers_cached(context);
        let content_type = metadata
            .get(&*tika_core_properties::CONTENT_TYPE_PARSER_OVERRIDE)
            .or_else(|| metadata.get(&*http_headers::CONTENT_TYPE));
        let mut type_ = content_type
            .and_then(MediaType::parse)
            .map(|t| self.registry.normalize(&t));
        while let Some(t) = type_ {
            if let Some(parser) = map.get(&t) {
                return Arc::clone(parser);
            }
            type_ = self.registry.supertype(&t);
        }
        Arc::clone(&self.fallback)
    }

    /// The Java `catch` ladder around the delegate's `parse`.
    fn map_failure(
        parser: &dyn Parser,
        e: TikaError,
        tis: &TikaInputStream,
        tag: u64,
        context: &ParseContext,
    ) -> TikaError {
        let throw_if_reached = || TempLimits::throw_if_reached(Some(context));
        let name = parser.class_name();
        match e {
            TikaError::TempLimitReached { .. } => e,
            e if e.is_tika_exception() => throw_if_reached().err().unwrap_or(e),
            e if e.is_io_exception() => {
                if tis.is_cause_of(&e) {
                    return match e {
                        TikaError::Io(io) => TikaError::Io(TaggedIoError::untag(io)),
                        other => other,
                    };
                }
                if let Err(t) = throw_if_reached() {
                    return t;
                }
                TikaError::tika(format!("TIKA-198: Illegal IOException from {name}")).with_source(e)
            }
            e if e.is_sax_exception() => {
                if let Err(w) = throw_if_write_limit_reached(&e) {
                    return w;
                }
                let e = match throw_if_tagged_by(e, tag) {
                    Ok(e) => e,
                    Err(cause) => return cause,
                };
                if let Err(t) = throw_if_reached() {
                    return t;
                }
                TikaError::tika(format!("TIKA-237: Illegal SAXException from {name}"))
                    .with_source(e)
            }
            TikaError::EmbeddedLimitReached { .. } => e,
            e => {
                if let Err(t) = throw_if_reached() {
                    return t;
                }
                TikaError::tika(format!("Unexpected RuntimeException from {name}")).with_source(e)
            }
        }
    }

    /// `recordEmbeddedMetadata`: at the outermost level, what the record
    /// collected goes into the document's metadata.
    fn record_embedded_metadata(metadata: &mut Metadata, context: &ParseContext) {
        let Some(record) = context.get::<ParseRecord>() else {
            return;
        };
        let exceptions = record.with_exceptions(|es| {
            es.iter()
                .map(|e| exception_utils::format(e, Some(context)))
                .collect::<Vec<_>>()
        });
        for e in exceptions {
            metadata.add(&tika_core_properties::EMBEDDED_EXCEPTION, &e);
        }
        for msg in record.get_warnings() {
            metadata.add(&tika_core_properties::EMBEDDED_WARNING, &msg);
        }
        if record.is_write_limit_reached() {
            metadata.set_bool(&tika_core_properties::WRITE_LIMIT_REACHED, true);
        }
        if record.is_embedded_count_limit_reached() {
            metadata.set_bool(&tika_core_properties::EMBEDDED_RESOURCE_LIMIT_REACHED, true);
        }
        if record.is_embedded_depth_limit_reached() {
            metadata.set_bool(&tika_core_properties::EMBEDDED_DEPTH_LIMIT_REACHED, true);
        }
        if record.is_task_deadline_reached() {
            metadata.set_bool(&tika_core_properties::TASK_DEADLINE_REACHED, true);
        }
        if record.is_external_reference_in_embedded() {
            metadata.set_bool(&tika_core_properties::XML_EXTERNAL_REFERENCE_EMBEDDED, true);
        }
        record.with_metadata_list(|list| {
            for m in list {
                for n in m.java_names() {
                    for v in m.get_values(n) {
                        metadata.reconstruct(n, v, true);
                    }
                }
            }
        });
    }
}

/// The text of a panic payload.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default()
}

impl Parser for CompositeParser {
    /// `getSupportedTypes(context)`: every type in the map.
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.get_parsers(context).into_keys().collect()
    }

    /// Picks the parser, runs it, and maps its failures as Java does: Tika
    /// and limit errors pass, the stream's own I/O errors and the
    /// handler's own SAX errors pass unwrapped, any other I/O, SAX or
    /// runtime failure (a panic here) becomes a `TikaException` naming the
    /// parser.
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let parser = self.get_parser(metadata, context);
        let record = match context.get::<ParseRecord>() {
            Some(r) => r.clone(),
            None => {
                let r = ParseRecord::new_instance(Some(context));
                context.set(Some(r.clone()));
                r
            }
        };
        ParseTimeout::get_or_create(Some(context));
        ParseTimeout::checkpoint_context(Some(context));

        let mut tagged = TaggedContentHandler::new(&mut *handler);
        let tag = tagged.tag();
        let parser_classname = get_parser_classname(&*parser);
        record.add_parser_class(&parser_classname);
        record_parser_details_by_name(&parser_classname, metadata);
        record.before_parse(metadata);

        let outcome = catch_unwind(AssertUnwindSafe(|| {
            parser.parse(tis, &mut tagged, metadata, context)
        }));
        drop(tagged);
        let result = match outcome {
            Ok(Ok(())) => TempLimits::throw_if_reached(Some(context)),
            Ok(Err(e)) => Err(Self::map_failure(&*parser, e, tis, tag, context)),
            Err(payload) => {
                let e = TikaError::Runtime {
                    message: panic_message(&*payload),
                };
                Err(Self::map_failure(&*parser, e, tis, tag, context))
            }
        };

        record.after_parse();
        if record.get_depth() == 0 {
            metadata.set_values(
                &tika_core_properties::TIKA_PARSED_BY_FULL_SET,
                &record.get_parsers(),
            );
            Self::record_embedded_metadata(metadata, context);
        }
        result
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.CompositeParser"
    }

    fn component_parsers(&self) -> Option<Vec<Arc<dyn Parser>>> {
        Some(self.parsers.clone())
    }
}
