// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.DefaultHtmlMapper`.

use crate::HtmlMapper;

/// `SAFE_ELEMENTS`, based on the XHTML 1.0 Strict DTD.
const SAFE_ELEMENTS: [(&str, &str); 37] = [
    ("H1", "h1"),
    ("H2", "h2"),
    ("H3", "h3"),
    ("H4", "h4"),
    ("H5", "h5"),
    ("H6", "h6"),
    ("P", "p"),
    ("PRE", "pre"),
    ("BLOCKQUOTE", "blockquote"),
    ("Q", "q"),
    ("UL", "ul"),
    ("OL", "ol"),
    ("MENU", "ul"),
    ("LI", "li"),
    ("DL", "dl"),
    ("DT", "dt"),
    ("DD", "dd"),
    ("TABLE", "table"),
    ("THEAD", "thead"),
    ("TBODY", "tbody"),
    ("TR", "tr"),
    ("TH", "th"),
    ("TD", "td"),
    ("ADDRESS", "address"),
    // TIKA-460 - add anchors
    ("A", "a"),
    // TIKA-463 - add additional elements that contain URLs (and their
    // sub-elements)
    ("MAP", "map"),
    ("AREA", "area"),
    ("IMG", "img"),
    ("FRAMESET", "frameset"),
    ("FRAME", "frame"),
    ("IFRAME", "iframe"),
    ("OBJECT", "object"),
    ("PARAM", "param"),
    ("INS", "ins"),
    ("DEL", "del"),
    // not presentation: dropping them turns x<sup>2</sup> into "x2"
    ("SUP", "sup"),
    ("SUB", "sub"),
];

/// `DISCARDABLE_ELEMENTS`.
const DISCARDABLE_ELEMENTS: [&str; 2] = ["STYLE", "SCRIPT"];

/// `SAFE_ATTRIBUTES`.
const SAFE_ATTRIBUTES: [(&str, &[&str]); 13] = [
    (
        "a",
        &[
            "charset", "type", "name", "href", "hreflang", "rel", "rev", "shape", "coords",
        ],
    ),
    (
        "img",
        &[
            "src", "alt", "longdesc", "height", "width", "usemap", "ismap",
        ],
    ),
    (
        "frame",
        &[
            "longdesc",
            "name",
            "src",
            "frameborder",
            "marginwidth",
            "marginheight",
            "noresize",
            "scrolling",
        ],
    ),
    (
        "iframe",
        &[
            "longdesc",
            "name",
            "src",
            "frameborder",
            "marginwidth",
            "marginheight",
            "scrolling",
            "align",
            "height",
            "width",
        ],
    ),
    (
        "link",
        &["charset", "href", "hreflang", "type", "rel", "rev", "media"],
    ),
    ("map", &["id", "class", "style", "title", "name"]),
    ("area", &["shape", "coords", "href", "nohref", "alt"]),
    (
        "object",
        &[
            "declare", "classid", "codebase", "data", "type", "codetype", "archive", "standby",
            "height", "width", "usemap", "name", "tabindex", "align", "border", "hspace", "vspace",
        ],
    ),
    ("param", &["id", "name", "value", "valuetype", "type"]),
    ("blockquote", &["cite"]),
    ("ins", &["cite", "datetime"]),
    ("del", &["cite", "datetime"]),
    ("q", &["cite"]),
];

/// `DefaultHtmlMapper`: keeps the structural XHTML 1.0 Strict elements
/// (and a few that carry URLs), drops `style` and `script` with their
/// content, and keeps a small set of attributes per element.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultHtmlMapper;

impl DefaultHtmlMapper {
    /// `DefaultHtmlMapper.INSTANCE`.
    pub const INSTANCE: DefaultHtmlMapper = DefaultHtmlMapper;
}

impl HtmlMapper for DefaultHtmlMapper {
    fn map_safe_element(&self, name: &str) -> Option<String> {
        SAFE_ELEMENTS
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.to_string())
    }

    fn is_discard_element(&self, name: &str) -> bool {
        DISCARDABLE_ELEMENTS.contains(&name)
    }

    /// Normalizes an attribute name; assumes the element name is valid and
    /// normalized.
    fn map_safe_attribute(&self, element_name: &str, attribute_name: &str) -> Option<String> {
        SAFE_ATTRIBUTES
            .iter()
            .find(|(e, _)| *e == element_name)
            .filter(|(_, attrs)| attrs.contains(&attribute_name))
            .map(|_| attribute_name.to_string())
    }
}
