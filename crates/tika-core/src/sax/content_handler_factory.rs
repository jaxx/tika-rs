// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.sax.ContentHandlerFactory`,
//! `StreamingContentHandlerFactory` and `BasicContentHandlerFactory`.

use std::fmt;
use std::io;

use crate::config::OutputLimits;
use crate::java::io::OutputStreamWriter;
use crate::parser::ParseContext;
use crate::sax::{
    BodyContentHandler, ContentHandler, DefaultHandler, StrictXhtmlValidator, ToHtmlContentHandler,
    ToMarkdownContentHandler, ToTextContentHandler, ToXmlContentHandler, WriteLimiter,
    WriteOutContentHandler,
};

/// `ContentHandlerFactory`: a fresh handler per document.
///
/// Java factories keep the `ParseContext` they were built with (for a
/// non-throwing write limit's `ParseRecord`); here the caller passes the
/// context when it asks for a handler.
pub trait ContentHandlerFactory: fmt::Debug + Send + Sync {
    /// `createHandler()`.
    fn create_handler(&self, context: Option<&ParseContext>) -> Box<dyn ContentHandler>;

    /// `handlerTypeName()`.
    fn handler_type_name(&self) -> String {
        "UNKNOWN".to_string()
    }

    /// `instanceof WriteLimiter`: the limit this factory gives its handlers.
    fn as_write_limiter(&self) -> Option<&dyn WriteLimiter> {
        None
    }
}

/// `StreamingContentHandlerFactory`: handlers that write to a stream.
pub trait StreamingContentHandlerFactory: ContentHandlerFactory {
    /// `createHandler(os, charset)`; an unknown charset name is an error.
    fn create_handler_for_stream<'a>(
        &self,
        os: Box<dyn io::Write + 'a>,
        charset: &str,
    ) -> io::Result<Box<dyn ContentHandler + 'a>>;
}

/// `BasicContentHandlerFactory.HANDLER_TYPE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandlerType {
    Body,
    /// Content not kept.
    Ignore,
    Text,
    Html,
    Xml,
    Markdown,
}

impl HandlerType {
    /// `name()`.
    pub fn name(self) -> &'static str {
        match self {
            HandlerType::Body => "BODY",
            HandlerType::Ignore => "IGNORE",
            HandlerType::Text => "TEXT",
            HandlerType::Html => "HTML",
            HandlerType::Xml => "XML",
            HandlerType::Markdown => "MARKDOWN",
        }
    }
}

/// `VALID_HANDLER_TYPE_NAMES`.
pub const VALID_HANDLER_TYPE_NAMES: &str = "text, txt, html, xml, body, markdown, md, ignore";

/// The standard handlers by [`HandlerType`], with an optional write limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BasicContentHandlerFactory {
    type_: HandlerType,
    write_limit: i32,
    throw_on_write_limit_reached: bool,
    validate_xhtml: bool,
}

impl Default for BasicContentHandlerFactory {
    /// Markdown, no limit.
    fn default() -> Self {
        Self::new(HandlerType::Markdown, -1)
    }
}

impl BasicContentHandlerFactory {
    /// `new BasicContentHandlerFactory(type, writeLimit)`: throws at the
    /// limit.
    pub fn new(type_: HandlerType, write_limit: i32) -> Self {
        Self::with_options(type_, write_limit, true)
    }

    /// `new BasicContentHandlerFactory(type, writeLimit,
    /// throwOnWriteLimitReached, parseContext)`. Java insists on a context
    /// when not throwing; here the context comes with
    /// [`create_handler`](ContentHandlerFactory::create_handler).
    pub fn with_options(
        type_: HandlerType,
        write_limit: i32,
        throw_on_write_limit_reached: bool,
    ) -> Self {
        BasicContentHandlerFactory {
            type_,
            write_limit,
            throw_on_write_limit_reached,
            validate_xhtml: false,
        }
    }

    /// `newInstance(type, context)`: the limit from the context's
    /// [`OutputLimits`].
    pub fn new_instance(type_: HandlerType, context: Option<&ParseContext>) -> Self {
        let limits = OutputLimits::get(context);
        Self::with_options(
            type_,
            limits.get_write_limit(),
            limits.is_throw_on_write_limit(),
        )
    }

    /// `parseHandlerType(name, defaultType)`: case-insensitive, with the
    /// aliases `txt` and `md`. Panics on an unknown name (Java's
    /// `IllegalArgumentException`): a typo must not silently become the
    /// default.
    pub fn parse_handler_type(
        name: Option<&str>,
        default: Option<HandlerType>,
    ) -> Option<HandlerType> {
        let Some(name) = name else {
            return default;
        };
        Some(match name.to_lowercase().as_str() {
            "xml" => HandlerType::Xml,
            "text" | "txt" => HandlerType::Text,
            "html" => HandlerType::Html,
            "body" => HandlerType::Body,
            "ignore" => HandlerType::Ignore,
            "markdown" | "md" => HandlerType::Markdown,
            _ => panic!(
                "Unrecognized handler type '{name}'. Valid types: {VALID_HANDLER_TYPE_NAMES}"
            ),
        })
    }

    pub fn get_type(&self) -> HandlerType {
        self.type_
    }

    pub fn set_type(&mut self, type_: HandlerType) {
        self.type_ = type_;
    }

    pub fn set_write_limit(&mut self, write_limit: i32) {
        self.write_limit = write_limit;
    }

    pub fn set_throw_on_write_limit_reached(&mut self, v: bool) {
        self.throw_on_write_limit_reached = v;
    }

    pub fn set_validate_xhtml(&mut self, v: bool) {
        self.validate_xhtml = v;
    }

    pub fn is_validate_xhtml(&self) -> bool {
        self.validate_xhtml
    }

    /// `maybeValidate`: behind a [`StrictXhtmlValidator`] when `validateXHTML`.
    fn maybe_validate<'a>(&self, h: Box<dyn ContentHandler + 'a>) -> Box<dyn ContentHandler + 'a> {
        if self.validate_xhtml {
            return Box::new(StrictXhtmlValidator::new(h));
        }
        h
    }

    fn format_handler(&self) -> Box<dyn ContentHandler> {
        match self.type_ {
            HandlerType::Html => Box::new(ToHtmlContentHandler::new()),
            HandlerType::Xml => Box::new(ToXmlContentHandler::new()),
            HandlerType::Markdown => Box::new(ToMarkdownContentHandler::new()),
            _ => Box::new(ToTextContentHandler::new()),
        }
    }
}

impl ContentHandlerFactory for BasicContentHandlerFactory {
    /// Body: the body as text, limited; ignore: a handler whose output is
    /// `""`; otherwise the format's serializer, limited when a limit is
    /// set.
    fn create_handler(&self, context: Option<&ParseContext>) -> Box<dyn ContentHandler> {
        let inner: Box<dyn ContentHandler> = match self.type_ {
            HandlerType::Body => Box::new(BodyContentHandler::new(
                WriteOutContentHandler::with_options(
                    ToTextContentHandler::new(),
                    self.write_limit,
                    self.throw_on_write_limit_reached,
                    context,
                ),
            )),
            HandlerType::Ignore => Box::new(DefaultHandler),
            _ => {
                let format = self.format_handler();
                if self.write_limit < 0 {
                    format
                } else {
                    Box::new(WriteOutContentHandler::with_options(
                        format,
                        self.write_limit,
                        self.throw_on_write_limit_reached,
                        context,
                    ))
                }
            }
        };
        self.maybe_validate(inner)
    }

    fn handler_type_name(&self) -> String {
        self.type_.name().to_string()
    }

    fn as_write_limiter(&self) -> Option<&dyn WriteLimiter> {
        Some(self)
    }
}

impl StreamingContentHandlerFactory for BasicContentHandlerFactory {
    /// As [`create_handler`](ContentHandlerFactory::create_handler), but
    /// written to `os` in `charset`; with a limit, the plain
    /// (throwing) `WriteOutContentHandler` around it.
    fn create_handler_for_stream<'a>(
        &self,
        os: Box<dyn io::Write + 'a>,
        charset: &str,
    ) -> io::Result<Box<dyn ContentHandler + 'a>> {
        if self.type_ == HandlerType::Ignore {
            return Ok(self.maybe_validate(Box::new(DefaultHandler)));
        }
        let inner: Box<dyn ContentHandler + 'a> = match self.type_ {
            HandlerType::Body => Box::new(BodyContentHandler::with_writer(
                OutputStreamWriter::new(os, charset)?,
            )),
            HandlerType::Html => Box::new(ToHtmlContentHandler::with_stream(os, charset)?),
            HandlerType::Xml => Box::new(ToXmlContentHandler::with_stream(os, charset)?),
            HandlerType::Markdown => Box::new(ToMarkdownContentHandler::with_stream(os, charset)?),
            _ => Box::new(ToTextContentHandler::with_stream(os, charset)?),
        };
        let h: Box<dyn ContentHandler + 'a> = if self.write_limit > -1 {
            Box::new(WriteOutContentHandler::new(inner, self.write_limit))
        } else {
            inner
        };
        Ok(self.maybe_validate(h))
    }
}

impl WriteLimiter for BasicContentHandlerFactory {
    fn get_write_limit(&self) -> i32 {
        self.write_limit
    }

    fn is_throw_on_write_limit_reached(&self) -> bool {
        self.throw_on_write_limit_reached
    }
}
