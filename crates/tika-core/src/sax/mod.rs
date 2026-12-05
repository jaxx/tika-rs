// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax`, on a stand-in for the `org.xml.sax`
//! interfaces it is built on.
//!
//! [`ContentHandler`] is `org.xml.sax.ContentHandler` plus the two things
//! Tika layers on it everywhere: `toString()` (a handler's output, see
//! [`ContentHandler::as_string`]) and `ContentHandlerDecorator`'s
//! forwarding. Every method has a default that forwards to
//! [`delegate`](ContentHandler::delegate) when there is one (catching
//! errors through [`handle_exception`](ContentHandler::handle_exception),
//! as `ContentHandlerDecorator` does) and does nothing otherwise (as
//! `DefaultHandler` does). A decorator implements `delegate` and overrides
//! what its Java class overrides; a plain handler overrides what it uses.
//!
//! Characters are `&str` (Java: a `char[]` slice, which may split a
//! surrogate pair across calls; here a call always holds whole chars).
//! Lengths that Java counts in `char`s are counted in UTF-16 units.

mod attributes;
mod body_content_handler;
mod content_handler_decorator;
mod content_handler_decorator_factory;
mod content_handler_factory;
mod element_mapping_content_handler;
mod embedded_content_handler;
mod end_document_shielding_content_handler;
mod expanded_title_content_handler;
mod link_content_handler;
mod markdown;
mod offline_content_handler;
mod phone_extracting_content_handler;
mod recursive_parser_wrapper_handler;
mod rich_text_content_handler;
mod safe_content_handler;
mod secure_content_handler;
mod standard_organizations;
mod standards_extracting_content_handler;
mod strict_xhtml_validator;
mod tagged_content_handler;
mod tee_content_handler;
mod text_and_attribute_content_handler;
mod text_content_handler;
mod to_markdown_content_handler;
mod to_text_content_handler;
mod to_xml_content_handler;
mod write_out_content_handler;
mod xhtml_content_handler;
mod xmp_content_handler;
pub mod xpath;

use std::sync::Arc;

pub use attributes::Attributes;
pub use body_content_handler::BodyContentHandler;
pub use content_handler_decorator::ContentHandlerDecorator;
pub use content_handler_decorator_factory::{
    ContentHandlerDecoratorFactory, NoopContentHandlerDecoratorFactory,
};
pub use content_handler_factory::{
    BasicContentHandlerFactory, ContentHandlerFactory, HandlerType, StreamingContentHandlerFactory,
    VALID_HANDLER_TYPE_NAMES,
};
pub use element_mapping_content_handler::{ElementMappingContentHandler, TargetElement};
pub use embedded_content_handler::{EmbeddedContentHandler, XhtmlBalancingHandler};
pub use end_document_shielding_content_handler::EndDocumentShieldingContentHandler;
pub use expanded_title_content_handler::ExpandedTitleContentHandler;
pub use link_content_handler::{Link, LinkContentHandler};
pub use offline_content_handler::{OfflineContentHandler, OfflineEntityResolver};
pub use phone_extracting_content_handler::{
    PhoneExtractingContentHandler, clean_phone_text, extract_phone_numbers,
};
pub use recursive_parser_wrapper_handler::{
    AbstractRecursiveParserWrapperHandler, RecursiveHandlerBase, RecursiveParserWrapperHandler,
};
pub use rich_text_content_handler::RichTextContentHandler;
pub use safe_content_handler::{SafeContentHandler, is_invalid_xml};
pub use secure_content_handler::SecureContentHandler;
pub use standard_organizations::{standard_organizations, standard_organizations_regex};
pub use standards_extracting_content_handler::{
    StandardReference, StandardReferenceBuilder, StandardsExtractingContentHandler,
    extract_standard_references,
};
pub use strict_xhtml_validator::StrictXhtmlValidator;
pub use tagged_content_handler::{TaggedContentHandler, throw_if_tagged_by};
pub use tee_content_handler::TeeContentHandler;
pub use text_and_attribute_content_handler::TextAndAttributeContentHandler;
pub use text_content_handler::TextContentHandler;
pub use to_markdown_content_handler::ToMarkdownContentHandler;
pub use to_text_content_handler::ToTextContentHandler;
pub use to_xml_content_handler::{ToHtmlContentHandler, ToXmlContentHandler};
pub(crate) use write_out_content_handler::utf16_prefix;
pub use write_out_content_handler::{WriteLimiter, WriteOutContentHandler};
pub use xhtml_content_handler::{ENDLINE, SaxOutputConfig, XHTML, XhtmlContentHandler};
pub use xmp_content_handler::XmpContentHandler;

use crate::error::TikaError;

/// What every handler event returns: `Err` is a `SAXException` (or one of
/// Tika's subclasses, such as `WriteLimitReached`).
pub type SaxResult = Result<(), TikaError>;

/// `org.xml.sax.EntityResolver`: asked by an XML parser for an external
/// entity or DTD. Answers the entity's bytes; `None` (Java: `null`) would
/// have the parser open the system id itself, which the Rust parser never
/// does: it reads nothing.
pub trait EntityResolver {
    fn resolve_entity(
        &mut self,
        public_id: Option<&str>,
        system_id: Option<&str>,
    ) -> Option<Vec<u8>>;
}

/// `org.xml.sax.Locator`: where in the source document an event comes
/// from.
pub trait Locator: Send + Sync {
    fn get_public_id(&self) -> Option<String>;
    fn get_system_id(&self) -> Option<String>;
    fn get_line_number(&self) -> i32;
    fn get_column_number(&self) -> i32;
}

/// Forward `$call` to the delegate, passing an error through
/// `handle_exception` (Java: `try { handler.x(); } catch (SAXException e)
/// { handleException(e); }`); without a delegate, do nothing.
macro_rules! forward {
    ($self:ident, $d:ident => $call:expr) => {{
        let r = match $self.delegate() {
            Some($d) => $call,
            None => return Ok(()),
        };
        match r {
            Ok(()) => Ok(()),
            Err(e) => $self.handle_exception(e),
        }
    }};
}

/// `org.xml.sax.ContentHandler` with Tika's decorator plumbing; see the
/// module docs.
pub trait ContentHandler {
    /// The handler this one decorates (`ContentHandlerDecorator`'s
    /// `handler`); `None` for a plain handler.
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        None
    }

    /// [`delegate`](Self::delegate), shared.
    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        None
    }

    /// `ContentHandlerDecorator.handleException`: pass the error to the
    /// decorated handler if it is a decorator, else return it.
    fn handle_exception(&mut self, e: TikaError) -> SaxResult {
        match self.delegate() {
            Some(d) => d.handle_exception(e),
            None => Err(e),
        }
    }

    /// `instanceof AbstractRecursiveParserWrapperHandler`: the shared
    /// handler a [`RecursiveParserWrapper`](crate::parser::RecursiveParserWrapper)
    /// reports each document to.
    fn as_recursive_parser_wrapper_handler(
        &self,
    ) -> Option<Arc<dyn AbstractRecursiveParserWrapperHandler>> {
        None
    }

    /// Java `toString()`: the handler's output (a decorator's is its
    /// delegate's); `""` where Java would print `Object.toString()`.
    fn as_string(&self) -> String {
        self.delegate_ref()
            .map(ContentHandler::as_string)
            .unwrap_or_default()
    }

    fn set_document_locator(&mut self, locator: Arc<dyn Locator>) {
        if let Some(d) = self.delegate() {
            d.set_document_locator(locator);
        }
    }

    fn start_document(&mut self) -> SaxResult {
        forward!(self, d => d.start_document())
    }

    fn end_document(&mut self) -> SaxResult {
        forward!(self, d => d.end_document())
    }

    fn start_prefix_mapping(&mut self, prefix: &str, uri: &str) -> SaxResult {
        forward!(self, d => d.start_prefix_mapping(prefix, uri))
    }

    fn end_prefix_mapping(&mut self, prefix: &str) -> SaxResult {
        forward!(self, d => d.end_prefix_mapping(prefix))
    }

    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        forward!(self, d => d.start_element(uri, local_name, q_name, atts))
    }

    fn end_element(&mut self, uri: &str, local_name: &str, q_name: &str) -> SaxResult {
        forward!(self, d => d.end_element(uri, local_name, q_name))
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        forward!(self, d => d.characters(ch))
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        forward!(self, d => d.ignorable_whitespace(ch))
    }

    fn processing_instruction(&mut self, target: &str, data: &str) -> SaxResult {
        forward!(self, d => d.processing_instruction(target, data))
    }

    fn skipped_entity(&mut self, name: &str) -> SaxResult {
        forward!(self, d => d.skipped_entity(name))
    }
}

/// Lets a caller keep its handler and lend it to a decorator or parser
/// (`Box::new(&mut handler)`), then read its output afterwards.
impl<H: ContentHandler + ?Sized> ContentHandler for &mut H {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        (**self).delegate()
    }
    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        (**self).delegate_ref()
    }
    fn handle_exception(&mut self, e: TikaError) -> SaxResult {
        (**self).handle_exception(e)
    }
    fn as_string(&self) -> String {
        (**self).as_string()
    }
    fn as_recursive_parser_wrapper_handler(
        &self,
    ) -> Option<Arc<dyn AbstractRecursiveParserWrapperHandler>> {
        (**self).as_recursive_parser_wrapper_handler()
    }
    fn set_document_locator(&mut self, locator: Arc<dyn Locator>) {
        (**self).set_document_locator(locator)
    }
    fn start_document(&mut self) -> SaxResult {
        (**self).start_document()
    }
    fn end_document(&mut self) -> SaxResult {
        (**self).end_document()
    }
    fn start_prefix_mapping(&mut self, prefix: &str, uri: &str) -> SaxResult {
        (**self).start_prefix_mapping(prefix, uri)
    }
    fn end_prefix_mapping(&mut self, prefix: &str) -> SaxResult {
        (**self).end_prefix_mapping(prefix)
    }
    fn start_element(&mut self, uri: &str, local: &str, q: &str, atts: &Attributes) -> SaxResult {
        (**self).start_element(uri, local, q, atts)
    }
    fn end_element(&mut self, uri: &str, local: &str, q: &str) -> SaxResult {
        (**self).end_element(uri, local, q)
    }
    fn characters(&mut self, ch: &str) -> SaxResult {
        (**self).characters(ch)
    }
    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        (**self).ignorable_whitespace(ch)
    }
    fn processing_instruction(&mut self, target: &str, data: &str) -> SaxResult {
        (**self).processing_instruction(target, data)
    }
    fn skipped_entity(&mut self, name: &str) -> SaxResult {
        (**self).skipped_entity(name)
    }
}

impl<H: ContentHandler + ?Sized> ContentHandler for Box<H> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        (**self).delegate()
    }
    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        (**self).delegate_ref()
    }
    fn handle_exception(&mut self, e: TikaError) -> SaxResult {
        (**self).handle_exception(e)
    }
    fn as_string(&self) -> String {
        (**self).as_string()
    }
    fn as_recursive_parser_wrapper_handler(
        &self,
    ) -> Option<Arc<dyn AbstractRecursiveParserWrapperHandler>> {
        (**self).as_recursive_parser_wrapper_handler()
    }
    fn set_document_locator(&mut self, locator: Arc<dyn Locator>) {
        (**self).set_document_locator(locator)
    }
    fn start_document(&mut self) -> SaxResult {
        (**self).start_document()
    }
    fn end_document(&mut self) -> SaxResult {
        (**self).end_document()
    }
    fn start_prefix_mapping(&mut self, prefix: &str, uri: &str) -> SaxResult {
        (**self).start_prefix_mapping(prefix, uri)
    }
    fn end_prefix_mapping(&mut self, prefix: &str) -> SaxResult {
        (**self).end_prefix_mapping(prefix)
    }
    fn start_element(&mut self, uri: &str, local: &str, q: &str, atts: &Attributes) -> SaxResult {
        (**self).start_element(uri, local, q, atts)
    }
    fn end_element(&mut self, uri: &str, local: &str, q: &str) -> SaxResult {
        (**self).end_element(uri, local, q)
    }
    fn characters(&mut self, ch: &str) -> SaxResult {
        (**self).characters(ch)
    }
    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        (**self).ignorable_whitespace(ch)
    }
    fn processing_instruction(&mut self, target: &str, data: &str) -> SaxResult {
        (**self).processing_instruction(target, data)
    }
    fn skipped_entity(&mut self, name: &str) -> SaxResult {
        (**self).skipped_entity(name)
    }
}

/// `org.xml.sax.helpers.DefaultHandler`: ignores every event.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultHandler;

impl ContentHandler for DefaultHandler {}
