// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.sax.OfflineContentHandler` and
//! `OfflineEntityResolver`, and `org.xml.sax.EntityResolver`.

use crate::parser::{ParseContext, ParseRecord};
use crate::sax::{ContentHandler, EntityResolver};

/// `OfflineEntityResolver`: answers every external DTD or entity with an
/// empty stream, and records what was asked for on the document's
/// metadata when a [`ParseRecord`] is in the context.
#[derive(Debug, Clone, Default)]
pub struct OfflineEntityResolver {
    record: Option<ParseRecord>,
}

impl OfflineEntityResolver {
    /// `new OfflineEntityResolver(context)`; `None` for Java's `null`. The
    /// record is looked up now (Java: at each resolution; the context's
    /// record does not change during a parse).
    pub fn new(context: Option<&ParseContext>) -> Self {
        OfflineEntityResolver {
            record: context.and_then(|c| c.get::<ParseRecord>()).cloned(),
        }
    }
}

impl EntityResolver for OfflineEntityResolver {
    fn resolve_entity(
        &mut self,
        public_id: Option<&str>,
        system_id: Option<&str>,
    ) -> Option<Vec<u8>> {
        if let Some(record) = &self.record {
            record.queue_external_reference(system_id.or(public_id));
        }
        Some(Vec::new())
    }
}

/// `OfflineContentHandler`: a decorator whose `resolveEntity` always
/// returns an empty stream, so an XML parser silently ignores external
/// entities.
pub struct OfflineContentHandler<H> {
    handler: H,
    resolver: OfflineEntityResolver,
}

impl<H: ContentHandler> OfflineContentHandler<H> {
    /// `new OfflineContentHandler(handler)`.
    pub fn new(handler: H) -> Self {
        Self::with_context(handler, None)
    }

    /// `new OfflineContentHandler(handler, context)`.
    pub fn with_context(handler: H, context: Option<&ParseContext>) -> Self {
        OfflineContentHandler {
            handler,
            resolver: OfflineEntityResolver::new(context),
        }
    }

    /// The decorated handler and the resolver, for a parse.
    pub fn parts(&mut self) -> (&mut H, &mut OfflineEntityResolver) {
        (&mut self.handler, &mut self.resolver)
    }

    pub fn into_inner(self) -> H {
        self.handler
    }
}

impl<H: ContentHandler> EntityResolver for OfflineContentHandler<H> {
    fn resolve_entity(
        &mut self,
        public_id: Option<&str>,
        system_id: Option<&str>,
    ) -> Option<Vec<u8>> {
        self.resolver.resolve_entity(public_id, system_id)
    }
}

impl<H: ContentHandler> ContentHandler for OfflineContentHandler<H> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&self.handler)
    }
}
