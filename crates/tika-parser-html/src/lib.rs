// SPDX-License-Identifier: Apache-2.0

//! Port of Tika's `tika-parser-html-module`: [`JSoupParser`] for HTML (and
//! XHTML, ASP, XUL and ASX, which are rarely well-formed), its
//! [`HtmlMapper`]s and the [`JsoupFilter`] hook.
//!
//! Java parses with jsoup; here [`dom`] builds jsoup's tree with html5ever
//! (see the crate README and `porting-status.md` for where they differ).

use std::sync::Arc;

use tika_core::parser::Parser;

mod composite_jsoup_filter;
mod default_html_mapper;
pub use tika_jsoup as dom;
mod html_handler;
mod html_mapper;
mod identity_html_mapper;
mod jsoup_filter;
mod jsoup_parser;
mod readability_jsoup_filter;
mod xhtml_downgrade_handler;

pub use composite_jsoup_filter::CompositeJsoupFilter;
pub use default_html_mapper::DefaultHtmlMapper;
pub use html_mapper::HtmlMapper;
pub use identity_html_mapper::IdentityHtmlMapper;
pub use jsoup_filter::JsoupFilter;
pub use jsoup_parser::{Config as JSoupParserConfig, JSoupParser};
pub use readability_jsoup_filter::ReadabilityJsoupFilter;
pub use xhtml_downgrade_handler::XhtmlDowngradeHandler;

/// The module's service-loaded parsers (`META-INF/services`).
pub fn parsers() -> Vec<Arc<dyn Parser>> {
    vec![Arc::new(JSoupParser::new())]
}
