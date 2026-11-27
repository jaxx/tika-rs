// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.WriteOutContentHandler` (and the
//! `WriteLimiter` interface, here [`WriteLimiter`]).

use std::fmt;

use crate::config::OutputLimits;
use crate::error::TikaError;
use crate::java::io::{StringWriter, Writer};
use crate::java::java_len;
use crate::parser::{ParseContext, ParseRecord};
use crate::sax::{ContentHandler, SaxResult, ToTextContentHandler};

/// `org.apache.tika.sax.WriteLimiter`: something that carries a write
/// limit.
pub trait WriteLimiter {
    fn get_write_limit(&self) -> i32;
    fn is_throw_on_write_limit_reached(&self) -> bool;
}

/// Passes events on until `write_limit` characters (UTF-16 units) have
/// gone through, then cuts the text at the limit and either returns
/// [`TikaError::WriteLimitReached`] or (not throwing) silently drops the
/// rest. `-1` is no limit.
pub struct WriteOutContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    write_limit: i32,
    write_count: i32,
    throw_on_write_limit_reached: bool,
    write_limit_reached: bool,
    /// Where a reached limit is recorded when not throwing.
    parse_record: Option<ParseRecord>,
}

impl fmt::Debug for WriteOutContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WriteOutContentHandler")
            .field("write_limit", &self.write_limit)
            .field("write_count", &self.write_count)
            .field("throw", &self.throw_on_write_limit_reached)
            .field("reached", &self.write_limit_reached)
            .finish_non_exhaustive()
    }
}

impl Default for WriteOutContentHandler<'_> {
    /// `new WriteOutContentHandler()`: into a string, 100 000 characters.
    fn default() -> Self {
        Self::with_limit(100 * 1000)
    }
}

impl<'a> WriteOutContentHandler<'a> {
    /// `new WriteOutContentHandler(handler, writeLimit)`: throws at the
    /// limit.
    pub fn new(handler: impl ContentHandler + 'a, write_limit: i32) -> Self {
        Self::with_options(handler, write_limit, true, None)
    }

    /// `new WriteOutContentHandler(writer, writeLimit)`.
    pub fn with_writer(writer: impl Writer + 'a, write_limit: i32) -> Self {
        Self::new(ToTextContentHandler::with_writer(writer), write_limit)
    }

    /// `new WriteOutContentHandler(writeLimit)`: into a string.
    pub fn with_limit(write_limit: i32) -> Self {
        Self::with_writer(StringWriter::new(), write_limit)
    }

    /// `new WriteOutContentHandler(handler, writeLimit,
    /// throwOnWriteLimitReached, parseContext)`. When not throwing, a reached
    /// limit is recorded in the context's [`ParseRecord`]: the one present
    /// now (Java looks it up when the limit is reached). Also readable as
    /// [`is_write_limit_reached`](Self::is_write_limit_reached).
    pub fn with_options(
        handler: impl ContentHandler + 'a,
        write_limit: i32,
        throw_on_write_limit_reached: bool,
        parse_context: Option<&ParseContext>,
    ) -> Self {
        WriteOutContentHandler {
            handler: Box::new(handler),
            write_limit,
            write_count: 0,
            throw_on_write_limit_reached,
            write_limit_reached: false,
            parse_record: parse_context
                .and_then(ParseContext::get::<ParseRecord>)
                .cloned(),
        }
    }

    /// `newInstance(handler, context)`: limit and throw flag from the
    /// context's [`OutputLimits`].
    pub fn new_instance(handler: impl ContentHandler + 'a, context: Option<&ParseContext>) -> Self {
        let limits = OutputLimits::get(context);
        Self::with_options(
            handler,
            limits.get_write_limit(),
            limits.is_throw_on_write_limit(),
            context,
        )
    }

    /// Whether the limit was reached (Java's `ParseRecord.isWriteLimitReached`
    /// in the non-throwing mode).
    pub fn is_write_limit_reached(&self) -> bool {
        self.write_limit_reached
    }

    /// Pass `ch`, or its part up to the limit; `whitespace` picks the
    /// event.
    fn limited(&mut self, ch: &str, whitespace: bool) -> SaxResult {
        if self.write_limit_reached {
            return Ok(());
        }
        let length = java_len(ch) as i64;
        let (part, reached) = if self.write_limit == -1
            || i64::from(self.write_count) + length <= i64::from(self.write_limit)
        {
            (ch, false)
        } else {
            (
                utf16_prefix(ch, (self.write_limit - self.write_count) as usize),
                true,
            )
        };
        let r = if whitespace {
            self.handler.ignorable_whitespace(part)
        } else {
            self.handler.characters(part)
        };
        if let Err(e) = r {
            self.handle_exception(e)?;
        }
        if reached {
            self.handle_write_limit_reached()
        } else {
            self.write_count += length as i32;
            Ok(())
        }
    }

    fn handle_write_limit_reached(&mut self) -> SaxResult {
        self.write_limit_reached = true;
        self.write_count = self.write_limit;
        if self.throw_on_write_limit_reached {
            Err(TikaError::write_limit_reached(self.write_limit))
        } else {
            if let Some(record) = &self.parse_record {
                record.set_write_limit_reached(true);
            }
            Ok(())
        }
    }
}

/// The longest prefix of `s` of at most `units` UTF-16 units (a pair Java
/// would split at the limit is left out whole).
pub(crate) fn utf16_prefix(s: &str, units: usize) -> &str {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        n += c.len_utf16();
        if n > units {
            return &s[..i];
        }
    }
    s
}

impl WriteLimiter for WriteOutContentHandler<'_> {
    fn get_write_limit(&self) -> i32 {
        self.write_limit
    }
    fn is_throw_on_write_limit_reached(&self) -> bool {
        self.throw_on_write_limit_reached
    }
}

impl ContentHandler for WriteOutContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        self.limited(ch, false)
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.limited(ch, true)
    }
}
