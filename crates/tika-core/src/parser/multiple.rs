// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.multiple`: `AbstractMultipleParser`,
//! `FallbackParser`, `SupplementingParser`.
//!
//! The abstract class is [`AbstractMultipleParser<H>`]; each subclass is a
//! [`MultipleParserHooks`] type and an alias ([`FallbackParser`],
//! [`SupplementingParser`]).

use std::collections::BTreeSet;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use crate::error::TikaError;
use crate::io::{CacheMemoryBudget, TikaInputStream};
use crate::metadata::{Metadata, tika_core_properties};
use crate::mime::{MediaType, MediaTypeRegistry};
use crate::parser::{ParseContext, Parser};
use crate::sax::{ContentHandler, ContentHandlerFactory};
use crate::utils::parser_utils::{clone_metadata, record_parser_details, record_parser_failure};

/// `AbstractMultipleParser.MetadataPolicy`: what happens when parsers give
/// different values for a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MetadataPolicy {
    /// Only the last parser's metadata.
    DiscardAll,
    /// The first parser's values win.
    FirstWins,
    /// The last parser's values win.
    LastWins,
    /// Every distinct value, first parser's first.
    KeepAll,
}

impl MetadataPolicy {
    /// `MetadataPolicy.values()`.
    pub const ALL: [MetadataPolicy; 4] = [
        MetadataPolicy::DiscardAll,
        MetadataPolicy::FirstWins,
        MetadataPolicy::LastWins,
        MetadataPolicy::KeepAll,
    ];

    /// The Java constant's name.
    pub fn name(self) -> &'static str {
        match self {
            MetadataPolicy::DiscardAll => "DISCARD_ALL",
            MetadataPolicy::FirstWins => "FIRST_WINS",
            MetadataPolicy::LastWins => "LAST_WINS",
            MetadataPolicy::KeepAll => "KEEP_ALL",
        }
    }
}

impl fmt::Display for MetadataPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The protected methods a subclass of `AbstractMultipleParser` provides.
pub trait MultipleParserHooks: fmt::Debug + Send + Sync {
    /// The subclass's Java class name.
    fn class_name(&self) -> &'static str;

    /// `parserPrepare(parser, metadata, context)`: before each parser.
    fn parser_prepare(
        &self,
        _parser: &dyn Parser,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) {
    }

    /// `parserCompleted(...)`: after each parser, with its failure if any;
    /// true to go on to the next parser.
    fn parser_completed(
        &self,
        parser: &dyn Parser,
        metadata: &mut Metadata,
        handler: &mut dyn ContentHandler,
        context: &mut ParseContext,
        failure: Option<&TikaError>,
    ) -> bool;
}

/// `AbstractMultipleParser`: runs several parsers over the same document,
/// rewinding the stream between them, and merges their metadata by a
/// [`MetadataPolicy`]. Every parser writes to the one handler (unless a
/// handler factory is given).
pub struct AbstractMultipleParser<H: MultipleParserHooks> {
    hooks: H,
    policy: MetadataPolicy,
    parsers: Vec<Arc<dyn Parser>>,
    offered_types: BTreeSet<MediaType>,
    registry: Option<MediaTypeRegistry>,
}

impl<H: MultipleParserHooks> fmt::Debug for AbstractMultipleParser<H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AbstractMultipleParser")
            .field("hooks", &self.hooks)
            .field("policy", &self.policy)
            .field(
                "parsers",
                &self
                    .parsers
                    .iter()
                    .map(|p| p.class_name())
                    .collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

/// `AbstractMultipleParser.METADATA_POLICY_CONFIG_KEY`.
pub const METADATA_POLICY_CONFIG_KEY: &str = "metadataPolicy";

/// `mergeMetadata(newMetadata, lastMetadata, policy)`: the parse tracking
/// keys (`X-TIKA:Parsed-By`, the embedded parser and exception) always
/// come from `new_metadata`.
pub fn merge_metadata(
    mut new_metadata: Metadata,
    last_metadata: &Metadata,
    policy: MetadataPolicy,
) -> Metadata {
    if policy == MetadataPolicy::DiscardAll {
        return new_metadata;
    }
    let tracking = [
        tika_core_properties::TIKA_PARSED_BY.name(),
        tika_core_properties::EMBEDDED_PARSER.name(),
        tika_core_properties::EMBEDDED_EXCEPTION.name(),
    ];
    for n in last_metadata.names() {
        if tracking.contains(&n) {
            continue;
        }
        let new_vals = new_metadata.get_values(n).to_vec();
        let old_vals = last_metadata.get_values(n);
        if new_vals.is_empty() {
            // only in the previous run: keep the old values
            for val in old_vals {
                new_metadata.reconstruct(n, val, true);
            }
        } else if old_vals == new_vals.as_slice() {
            continue;
        } else {
            match policy {
                MetadataPolicy::FirstWins => {
                    new_metadata.remove(n);
                    for val in old_vals {
                        new_metadata.reconstruct(n, val, true);
                    }
                }
                // the last parser has already won
                MetadataPolicy::LastWins => {}
                MetadataPolicy::KeepAll => {
                    let mut vals: Vec<&str> = old_vals.iter().map(String::as_str).collect();
                    new_metadata.remove(n);
                    for val in old_vals {
                        new_metadata.reconstruct(n, val, true);
                    }
                    for val in &new_vals {
                        if !vals.contains(&val.as_str()) {
                            new_metadata.reconstruct(n, val, true);
                            vals.push(val);
                        }
                    }
                }
                MetadataPolicy::DiscardAll => unreachable!("returned above"),
            }
        }
    }
    new_metadata
}

/// Where each parser's events go.
enum Handlers<'h> {
    One(&'h mut dyn ContentHandler),
    Factory(&'h dyn ContentHandlerFactory),
}

impl<H: MultipleParserHooks> AbstractMultipleParser<H> {
    /// `new AbstractMultipleParser(registry, policy, parsers)` with the
    /// subclass's hooks. The offered types are every parser's (asked with
    /// an empty context).
    pub fn with_hooks(
        hooks: H,
        registry: Option<MediaTypeRegistry>,
        policy: MetadataPolicy,
        parsers: Vec<Arc<dyn Parser>>,
    ) -> Self {
        let empty = ParseContext::new();
        let offered_types = parsers
            .iter()
            .flat_map(|p| p.get_supported_types(&empty))
            .collect();
        AbstractMultipleParser {
            hooks,
            policy,
            parsers,
            offered_types,
            registry,
        }
    }

    pub fn hooks(&self) -> &H {
        &self.hooks
    }

    /// `getMediaTypeRegistry()`.
    pub fn get_media_type_registry(&self) -> Option<&MediaTypeRegistry> {
        self.registry.as_ref()
    }

    /// `setMediaTypeRegistry(registry)`.
    pub fn set_media_type_registry(&mut self, registry: Option<MediaTypeRegistry>) {
        self.registry = registry;
    }

    /// `getMetadataPolicy()`.
    pub fn get_metadata_policy(&self) -> MetadataPolicy {
        self.policy
    }

    /// `getAllParsers()`.
    pub fn get_all_parsers(&self) -> Vec<Arc<dyn Parser>> {
        self.parsers.clone()
    }

    /// The deprecated `parse(tis, handlerFactory, metadata, context)`: each
    /// parser gets a new handler from the factory (which the caller never
    /// sees, as in Java).
    pub fn parse_with_factory(
        &self,
        tis: &mut TikaInputStream,
        handlers: &dyn ContentHandlerFactory,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.parse_all(tis, Handlers::Factory(handlers), metadata, context)
    }

    fn parse_all(
        &self,
        tis: &mut TikaInputStream,
        mut handlers: Handlers<'_>,
        original_metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        // rewound between the parsers
        tis.enable_rewind_with(context.get_arc::<CacheMemoryBudget>())?;
        // the metadata between parsers, to apply the policy
        let mut last_metadata = clone_metadata(original_metadata);
        let mut metadata = clone_metadata(&last_metadata);
        for p in &self.parsers {
            let mut own_handler = match &handlers {
                Handlers::Factory(factory) => Some(factory.create_handler(Some(context))),
                Handlers::One(_) => None,
            };
            let handler: &mut dyn ContentHandler = match (&mut own_handler, &mut handlers) {
                (Some(own), _) => &mut **own,
                (None, Handlers::One(h)) => &mut **h,
                (None, Handlers::Factory(_)) => unreachable!("created above"),
            };

            record_parser_details(&**p, original_metadata);
            // a near-empty metadata, merged after
            metadata = clone_metadata(original_metadata);
            self.hooks.parser_prepare(&**p, &mut metadata, context);

            // Java catches every Exception, the unchecked ones too
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                p.parse(tis, &mut *handler, &mut metadata, context)
            }));
            let failure = match outcome {
                Ok(Ok(())) => None,
                Ok(Err(e)) => Some(e),
                Err(payload) => Some(TikaError::from_panic(&*payload)),
            };
            if let Some(e) = &failure {
                // recorded where it cannot get lost or overwritten
                record_parser_failure(&**p, e, original_metadata, Some(context));
                record_parser_failure(&**p, e, &mut metadata, Some(context));
            }

            let try_next = self.hooks.parser_completed(
                &**p,
                &mut metadata,
                handler,
                context,
                failure.as_ref(),
            );
            metadata = merge_metadata(metadata, &last_metadata, self.policy);

            if !try_next {
                if let Some(failure) = failure {
                    if failure.is_io_exception()
                        || failure.is_sax_exception()
                        || failure.is_tika_exception()
                    {
                        return Err(failure);
                    }
                    // Java appends the parser's toString (class@hash)
                    return Err(TikaError::tika(format!(
                        "Unexpected RuntimeException from {}",
                        p.class_name()
                    ))
                    .with_source(failure));
                }
                break;
            }
            last_metadata = clone_metadata(&metadata);
            tis.rewind()?;
        }

        // the latest metadata back onto the caller's
        for n in metadata.names() {
            original_metadata.remove(n);
            for val in metadata.get_values(n) {
                original_metadata.reconstruct(n, val, true);
            }
        }
        Ok(())
    }
}

impl<H: MultipleParserHooks> Parser for AbstractMultipleParser<H> {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        self.offered_types.clone()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.parse_all(tis, Handlers::One(handler), metadata, context)
    }

    fn class_name(&self) -> &'static str {
        self.hooks.class_name()
    }
}

/// `FallbackParser`'s hooks: stop at the first parser that does not fail.
#[derive(Debug, Clone, Copy, Default)]
pub struct Fallback;

impl MultipleParserHooks for Fallback {
    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.multiple.FallbackParser"
    }

    fn parser_completed(
        &self,
        _parser: &dyn Parser,
        _metadata: &mut Metadata,
        _handler: &mut dyn ContentHandler,
        _context: &mut ParseContext,
        failure: Option<&TikaError>,
    ) -> bool {
        // try the next parser only after a failure
        failure.is_some()
    }
}

/// `FallbackParser`: tries each parser in turn until one succeeds. Every
/// parser that runs writes to the handler, so a failing parser's partial
/// output stays in it.
pub type FallbackParser = AbstractMultipleParser<Fallback>;

impl AbstractMultipleParser<Fallback> {
    /// `FallbackParser.allowedPolicies`.
    pub const ALLOWED_POLICIES: [MetadataPolicy; 4] = MetadataPolicy::ALL;

    /// `new FallbackParser(registry, policy, parsers)`.
    pub fn new(
        registry: Option<MediaTypeRegistry>,
        policy: MetadataPolicy,
        parsers: Vec<Arc<dyn Parser>>,
    ) -> Self {
        Self::with_hooks(Fallback, registry, policy, parsers)
    }
}

/// `SupplementingParser`'s hooks: run every parser, failed or not.
#[derive(Debug, Clone, Copy, Default)]
pub struct Supplementing;

impl MultipleParserHooks for Supplementing {
    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.multiple.SupplementingParser"
    }

    fn parser_completed(
        &self,
        _parser: &dyn Parser,
        _metadata: &mut Metadata,
        _handler: &mut dyn ContentHandler,
        _context: &mut ParseContext,
        _failure: Option<&TikaError>,
    ) -> bool {
        true
    }
}

/// `SupplementingParser`: runs every parser, each adding its text and
/// metadata (merged by the policy, which cannot be `DiscardAll`).
pub type SupplementingParser = AbstractMultipleParser<Supplementing>;

impl AbstractMultipleParser<Supplementing> {
    /// `SupplementingParser.allowedPolicies`.
    pub const ALLOWED_POLICIES: [MetadataPolicy; 3] = [
        MetadataPolicy::FirstWins,
        MetadataPolicy::LastWins,
        MetadataPolicy::KeepAll,
    ];

    /// `new SupplementingParser(registry, policy, parsers)`. Panics for
    /// `DiscardAll` (Java's `IllegalArgumentException`).
    pub fn new(
        registry: Option<MediaTypeRegistry>,
        policy: MetadataPolicy,
        parsers: Vec<Arc<dyn Parser>>,
    ) -> Self {
        assert!(
            Self::ALLOWED_POLICIES.contains(&policy),
            "Unsupported policy for SupplementingParser: {policy}"
        );
        Self::with_hooks(Supplementing, registry, policy, parsers)
    }
}
