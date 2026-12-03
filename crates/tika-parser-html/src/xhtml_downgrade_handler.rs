// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.XHTMLDowngradeHandler`.

use tika_core::sax::{Attributes, ContentHandler, SaxResult};

/// `XHTMLDowngradeHandler`: turns namespaced XHTML events into the plain
/// HTML events [`HtmlHandler`](crate::html_handler) expects: element names
/// upper-cased without a namespace, namespaced and `xmlns` attributes
/// dropped, prefix mappings dropped.
#[derive(Debug)]
pub struct XhtmlDowngradeHandler<H> {
    handler: H,
}

impl<H: ContentHandler> XhtmlDowngradeHandler<H> {
    pub fn new(handler: H) -> Self {
        XhtmlDowngradeHandler { handler }
    }

    /// The decorated handler.
    pub fn into_inner(self) -> H {
        self.handler
    }
}

/// `toUpperCase(Locale.ENGLISH)`.
fn upper(s: &str) -> String {
    s.to_uppercase()
}

impl<H: ContentHandler> ContentHandler for XhtmlDowngradeHandler<H> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&self.handler)
    }

    fn start_element(
        &mut self,
        _uri: &str,
        local_name: &str,
        _q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        let upper = upper(local_name);
        let mut attributes = Attributes::new();
        for i in 0..atts.get_length() {
            let auri = atts.get_uri(i).unwrap_or("");
            let local = atts.get_local_name(i).unwrap_or("");
            let qname = atts.get_q_name(i).unwrap_or("");
            if auri.is_empty() && local != "xmlns" && !qname.starts_with("xmlns:") {
                attributes.add_attribute(
                    auri,
                    local,
                    qname,
                    atts.get_type(i).unwrap_or(""),
                    atts.get_value(i).unwrap_or(""),
                );
            }
        }
        self.handler.start_element("", &upper, &upper, &attributes)
    }

    fn end_element(&mut self, _uri: &str, local_name: &str, _q_name: &str) -> SaxResult {
        let upper = upper(local_name);
        self.handler.end_element("", &upper, &upper)
    }

    fn start_prefix_mapping(&mut self, _prefix: &str, _uri: &str) -> SaxResult {
        Ok(())
    }

    fn end_prefix_mapping(&mut self, _prefix: &str) -> SaxResult {
        Ok(())
    }
}
