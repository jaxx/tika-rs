// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.RegexUtils`.

use std::sync::LazyLock;

use crate::java::regex::{CASE_INSENSITIVE, JavaRegex, MULTILINE};

const LINKS_REGEX: &str = concat!(
    "([A-Za-z][A-Za-z0-9+.-]{1,120}:",
    "[A-Za-z0-9/](([A-Za-z0-9$_.+!*,;/?:@&~=-])|%[A-Fa-f0-9]{2}){1,333}",
    "(#([a-zA-Z0-9][a-zA-Z0-9$_.+!*,;/?:@&~=%-]{0,1000}))?)"
);

static LINKS_PATTERN: LazyLock<JavaRegex> = LazyLock::new(|| {
    JavaRegex::compile(LINKS_REGEX, CASE_INSENSITIVE | MULTILINE).expect("a valid pattern")
});

/// `extractLinks(content)`: the URLs (`scheme:...`) in `content`, in
/// order; empty for `None` or empty content.
pub fn extract_links(content: Option<&str>) -> Vec<String> {
    let Some(content) = content.filter(|c| !c.is_empty()) else {
        return Vec::new();
    };
    let mut extractions = Vec::new();
    let mut from = 0;
    while let Some(m) = LINKS_PATTERN.find_at(content, from) {
        extractions.push(m.as_str().to_string());
        // a link is never empty, so the search always advances
        from = m.end();
    }
    extractions
}
