// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.HtmlMapper`.

use std::fmt;

/// `HtmlMapper`: maps HTML elements and attributes to Tika's XHTML
/// dialect. Put an `Arc<dyn HtmlMapper>` in the [`ParseContext`] to replace
/// [`DefaultHtmlMapper`].
///
/// [`ParseContext`]: tika_core::parser::ParseContext
/// [`DefaultHtmlMapper`]: crate::DefaultHtmlMapper
pub trait HtmlMapper: fmt::Debug + Send + Sync {
    /// `mapSafeElement(name)`: the XHTML element (lower case) for an HTML
    /// element (upper case), or `None` when it is not in the dialect: the
    /// element is dropped, its content kept. "Safe" means valid in the
    /// output dialect, not sanitised.
    fn map_safe_element(&self, name: &str) -> Option<String>;

    /// `isDiscardElement(name)`: whether all content of the HTML element
    /// (upper case) is dropped.
    fn is_discard_element(&self, name: &str) -> bool;

    /// `mapSafeAttribute(elementName, attributeName)`: the XHTML attribute
    /// (lower case) for an attribute of an element (both lower case), or
    /// `None` to drop it. Values are not inspected.
    fn map_safe_attribute(&self, element_name: &str, attribute_name: &str) -> Option<String>;
}
