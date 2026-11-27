// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.TaggedContentHandler`.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::TikaError;
use crate::sax::{ContentHandler, SaxResult};

static NEXT_TAG: AtomicU64 = AtomicU64::new(1);

/// A decorator that tags the errors of the handler it wraps
/// ([`TikaError::TaggedSax`]), so a caller can tell them from a parser's
/// own SAX errors. Java tags with the handler object itself; here with a
/// unique number.
pub struct TaggedContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    tag: u64,
}

impl fmt::Debug for TaggedContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TaggedContentHandler")
            .field("tag", &self.tag)
            .finish_non_exhaustive()
    }
}

impl<'a> TaggedContentHandler<'a> {
    pub fn new(proxy: impl ContentHandler + 'a) -> Self {
        TaggedContentHandler {
            handler: Box::new(proxy),
            tag: NEXT_TAG.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// This handler's tag.
    pub fn tag(&self) -> u64 {
        self.tag
    }

    /// `isCauseOf(exception)`: was `e` tagged by this handler?
    pub fn is_cause_of(&self, e: &TikaError) -> bool {
        is_tagged_by(e, self.tag)
    }

    /// `throwIfCauseOf(exception)`: `Err` with the wrapped error if `e` was
    /// tagged by this handler, else `Ok(e)` back.
    pub fn throw_if_cause_of(&self, e: TikaError) -> Result<TikaError, TikaError> {
        throw_if_tagged_by(e, self.tag)
    }
}

/// Was `e` tagged with `tag`?
pub(crate) fn is_tagged_by(e: &TikaError, tag: u64) -> bool {
    matches!(e, TikaError::TaggedSax { tag: t, .. } if *t == tag)
}

/// `throwIfCauseOf` for a known tag (the handler itself may be lent out).
pub fn throw_if_tagged_by(e: TikaError, tag: u64) -> Result<TikaError, TikaError> {
    match e {
        TikaError::TaggedSax { tag: t, cause } if t == tag => Err(*cause),
        other => Ok(other),
    }
}

impl ContentHandler for TaggedContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }

    /// Wraps `e` in this handler's tag; an error it already tagged (handed
    /// back down by an outer decorator) passes unchanged.
    fn handle_exception(&mut self, e: TikaError) -> SaxResult {
        if is_tagged_by(&e, self.tag) {
            return Err(e);
        }
        Err(TikaError::TaggedSax {
            tag: self.tag,
            cause: Box::new(e),
        })
    }
}
