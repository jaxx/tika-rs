// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.MimeType` and its nested `RootXML`.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

use crate::mime::{Magic, MediaType};

/// A media type from the mime-types database, with its description,
/// extensions, magics and root-XML rules.
///
/// Built by `MimeTypesReader` (the mutators are package-private in Java
/// and `pub` here), then shared read-only. Equal, ordered and hashed by
/// its media type only.
#[derive(Debug, Clone)]
pub struct MimeType {
    type_: MediaType,
    acronym: String,
    uti: String,
    /// Java `List<URI>`; the reader validates each link.
    links: Vec<String>,
    description: String,
    magics: Option<Vec<Magic>>,
    root_xml: Option<Vec<RootXml>>,
    extensions: Option<Vec<String>>,
    is_interpreted: bool,
}

impl MimeType {
    /// `new MimeType(type)` (package-private in Java; `MimeTypes.forName`
    /// keeps the registry up to date).
    pub fn new(type_: MediaType) -> Self {
        MimeType {
            type_,
            acronym: String::new(),
            uti: String::new(),
            links: Vec::new(),
            description: String::new(),
            magics: None,
            root_xml: None,
            extensions: None,
            is_interpreted: false,
        }
    }

    /// `isValid(name)`: `token "/" token` per RFC 2054 section 5.3.
    pub fn is_valid(name: &str) -> bool {
        let bytes = name.as_bytes();
        let mut slash = false;
        // Any non-ASCII char is >= 127 in Java, and every byte of its
        // UTF-8 form is too, so a byte walk returns the same answer.
        for (i, &ch) in bytes.iter().enumerate() {
            if ch <= b' '
                || ch >= 127
                || matches!(
                    ch,
                    b'(' | b')'
                        | b'<'
                        | b'>'
                        | b'@'
                        | b','
                        | b';'
                        | b':'
                        | b'\\'
                        | b'"'
                        | b'['
                        | b']'
                        | b'?'
                        | b'='
                )
            {
                return false;
            } else if ch == b'/' {
                if slash || i == 0 || i + 1 == bytes.len() {
                    return false;
                }
                slash = true;
            }
        }
        slash
    }

    pub fn get_type(&self) -> &MediaType {
        &self.type_
    }

    pub fn get_name(&self) -> String {
        self.type_.to_string()
    }

    pub fn get_description(&self) -> &str {
        &self.description
    }

    pub fn set_description(&mut self, description: &str) {
        self.description = description.to_string();
    }

    pub fn get_acronym(&self) -> &str {
        &self.acronym
    }

    pub fn set_acronym(&mut self, v: &str) {
        self.acronym = v.to_string();
    }

    pub fn get_uniform_type_identifier(&self) -> &str {
        &self.uti
    }

    pub fn set_uniform_type_identifier(&mut self, v: &str) {
        self.uti = v.to_string();
    }

    pub fn get_links(&self) -> &[String] {
        &self.links
    }

    pub fn add_link(&mut self, link: String) {
        self.links.push(link);
    }

    /// `addRootXML`; panics like Java when both names are empty.
    pub fn add_root_xml(&mut self, namespace_uri: Option<&str>, local_name: Option<&str>) {
        let x = RootXml::new(self.type_.clone(), namespace_uri, local_name);
        self.root_xml.get_or_insert_with(Vec::new).push(x);
    }

    pub fn matches_xml(&self, namespace_uri: Option<&str>, local_name: Option<&str>) -> bool {
        self.root_xml
            .iter()
            .flatten()
            .any(|x| x.matches(namespace_uri, local_name))
    }

    pub fn has_root_xml(&self) -> bool {
        self.root_xml.is_some()
    }

    pub fn get_root_xmls(&self) -> &[RootXml] {
        self.root_xml.as_deref().unwrap_or_default()
    }

    pub fn get_magics(&self) -> &[Magic] {
        self.magics.as_deref().unwrap_or_default()
    }

    pub fn add_magic(&mut self, magic: Magic) {
        self.magics.get_or_insert_with(Vec::new).push(magic);
    }

    /// Always 0 (a constant in Java).
    pub fn get_min_length(&self) -> usize {
        0
    }

    pub fn has_magic(&self) -> bool {
        self.magics.is_some()
    }

    pub fn matches_magic(&self, data: &[u8]) -> bool {
        self.get_magics().iter().any(|m| m.eval(data))
    }

    pub fn matches(&self, data: &[u8]) -> bool {
        self.matches_magic(data)
    }

    /// Whether the type is a server-side scripting technology.
    pub fn is_interpreted(&self) -> bool {
        self.is_interpreted
    }

    pub fn set_interpreted(&mut self, interpreted: bool) {
        self.is_interpreted = interpreted;
    }

    /// The preferred extension, or `""`.
    pub fn get_extension(&self) -> &str {
        self.extensions.as_ref().map_or("", |e| e[0].as_str())
    }

    /// All known extensions, best first.
    pub fn get_extensions(&self) -> &[String] {
        self.extensions.as_deref().unwrap_or_default()
    }

    /// `addExtension`: appended unless already known.
    pub fn add_extension(&mut self, extension: &str) {
        let extensions = self.extensions.get_or_insert_with(Vec::new);
        if !extensions.iter().any(|e| e == extension) {
            extensions.push(extension.to_string());
        }
    }
}

impl PartialEq for MimeType {
    fn eq(&self, other: &Self) -> bool {
        self.type_ == other.type_
    }
}

impl Eq for MimeType {}

impl Hash for MimeType {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.type_.hash(state);
    }
}

impl PartialOrd for MimeType {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for MimeType {
    fn cmp(&self, other: &Self) -> Ordering {
        self.type_.cmp(&other.type_)
    }
}

impl fmt::Display for MimeType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.type_)
    }
}

/// `MimeType.RootXML`: a root element namespace and/or local name. Holds
/// the owning type's media type instead of the `MimeType` (as `Magic`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootXml {
    type_: MediaType,
    namespace_uri: Option<String>,
    local_name: Option<String>,
}

fn is_empty(s: Option<&str>) -> bool {
    s.is_none_or(str::is_empty)
}

impl RootXml {
    pub fn new(type_: MediaType, namespace_uri: Option<&str>, local_name: Option<&str>) -> Self {
        if is_empty(namespace_uri) && is_empty(local_name) {
            panic!("Both namespaceURI and localName cannot be empty");
        }
        RootXml {
            type_,
            namespace_uri: namespace_uri.map(str::to_string),
            local_name: local_name.map(str::to_string),
        }
    }

    /// An empty (or missing) namespace or local name here only matches an
    /// empty (or missing) one.
    pub fn matches(&self, namespace_uri: Option<&str>, local_name: Option<&str>) -> bool {
        let own_ns = self.namespace_uri.as_deref();
        if !is_empty(own_ns) {
            if own_ns != namespace_uri {
                return false;
            }
        } else if !is_empty(namespace_uri) {
            return false;
        }
        let own_name = self.local_name.as_deref();
        if !is_empty(own_name) {
            own_name == local_name
        } else {
            is_empty(local_name)
        }
    }

    pub fn get_type(&self) -> &MediaType {
        &self.type_
    }

    pub fn get_name_space_uri(&self) -> Option<&str> {
        self.namespace_uri.as_deref()
    }

    pub fn get_local_name(&self) -> Option<&str> {
        self.local_name.as_deref()
    }
}

impl fmt::Display for RootXml {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}, {}, {}",
            self.type_,
            self.namespace_uri.as_deref().unwrap_or("null"),
            self.local_name.as_deref().unwrap_or("null")
        )
    }
}
