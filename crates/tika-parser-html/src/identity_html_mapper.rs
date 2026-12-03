// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.IdentityHtmlMapper`.

use crate::HtmlMapper;

/// `IdentityHtmlMapper`: keeps every element and attribute, lower-cased,
/// and discards nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct IdentityHtmlMapper;

impl IdentityHtmlMapper {
    /// `IdentityHtmlMapper.INSTANCE`.
    pub const INSTANCE: IdentityHtmlMapper = IdentityHtmlMapper;
}

impl HtmlMapper for IdentityHtmlMapper {
    fn map_safe_element(&self, name: &str) -> Option<String> {
        // toLowerCase(Locale.ENGLISH)
        Some(name.to_lowercase())
    }

    fn is_discard_element(&self, _name: &str) -> bool {
        false
    }

    fn map_safe_attribute(&self, _element_name: &str, attribute_name: &str) -> Option<String> {
        Some(attribute_name.to_lowercase())
    }
}
