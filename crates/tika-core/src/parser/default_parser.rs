// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.DefaultParser`.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::Arc;

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::java::java_compare;
use crate::metadata::Metadata;
use crate::mime::{MediaType, MediaTypeRegistry};
use crate::parser::{CompositeParser, ParseContext, Parser, ParserMap};
use crate::sax::ContentHandler;

/// The parsers Java's `ServiceLoader` would find, as a [`CompositeParser`]
/// that never dispatches to an enricher.
///
/// Java discovers the parsers; here the caller passes them (see
/// [`with_parsers`](Self::with_parsers)). tika-core itself provides none.
/// Java's dynamic providers, and the encoding detector and renderer it
/// hands each parser, wait for those components.
#[derive(Debug, Clone)]
pub struct DefaultParser {
    composite: CompositeParser,
    excluded: Vec<String>,
}

impl Default for DefaultParser {
    fn default() -> Self {
        Self::new()
    }
}

/// `CompareUtils.compareClassName`: by name, a Tika class (Java
/// `org.apache.tika.`, or a Rust `tika_` path) after any other.
fn compare_class_name(a: &str, b: &str) -> Ordering {
    let tika = |n: &str| n.starts_with("org.apache.tika.") || n.starts_with("tika_");
    match (tika(a), tika(b)) {
        (x, y) if x == y => java_compare(a, b),
        (true, _) => Ordering::Greater,
        _ => Ordering::Less,
    }
}

impl DefaultParser {
    /// `new DefaultParser()`: the default registry, no parsers.
    pub fn new() -> Self {
        Self::with_parsers(None, Vec::new(), &[])
    }

    /// `new DefaultParser(registry, loader, excludeParsers)`: `parsers` are
    /// what Java's `ServiceLoader` would find. Those whose
    /// [`class_name`](Parser::class_name) is in `exclude` are dropped; the
    /// rest are ordered by class name, then reversed, so a parser from
    /// outside Tika wins a type over Tika's own. `registry` defaults to
    /// the default registry.
    pub fn with_parsers(
        registry: Option<MediaTypeRegistry>,
        parsers: Vec<Arc<dyn Parser>>,
        exclude: &[&str],
    ) -> Self {
        let mut parsers: Vec<Arc<dyn Parser>> = parsers
            .into_iter()
            .filter(|p| !exclude.contains(&p.class_name()))
            .collect();
        parsers.sort_by(|a, b| compare_class_name(a.class_name(), b.class_name()));
        parsers.reverse();
        let mut composite = match registry {
            Some(r) => CompositeParser::new(r, parsers),
            None => CompositeParser::with_default_registry(parsers),
        };
        composite.set_skip_enrichers(true);
        DefaultParser {
            composite,
            excluded: exclude.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// `getParsers(context)`: the component parsers' types, enrichers left
    /// out (an enricher on the classpath is never dispatched to).
    pub fn get_parsers(&self, context: &ParseContext) -> ParserMap {
        self.composite.get_parsers(context)
    }

    /// `getAllComponentParsers()`, enrichers included.
    pub fn get_all_component_parsers(&self) -> &[Arc<dyn Parser>] {
        self.composite.get_all_component_parsers()
    }

    /// `getExcludedClasses()`.
    pub fn get_excluded_classes(&self) -> &[String] {
        &self.excluded
    }

    pub fn get_media_type_registry(&self) -> &MediaTypeRegistry {
        self.composite.get_media_type_registry()
    }

    pub fn get_fallback(&self) -> &Arc<dyn Parser> {
        self.composite.get_fallback()
    }

    pub fn set_fallback(&mut self, fallback: Arc<dyn Parser>) {
        self.composite.set_fallback(fallback);
    }

    /// The [`CompositeParser`] this is (Java: the superclass).
    pub fn as_composite(&self) -> &CompositeParser {
        &self.composite
    }
}

impl Parser for DefaultParser {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.composite.get_supported_types(context)
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.composite.parse(tis, handler, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.DefaultParser"
    }

    fn component_parsers(&self) -> Option<Vec<Arc<dyn Parser>>> {
        self.composite.component_parsers()
    }

    fn is_default_parser(&self) -> bool {
        true
    }
}
