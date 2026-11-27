// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.MimeTypesReader` and
//! `MimeTypesReaderMetKeys`.

use std::collections::HashSet;
use std::io::Read;

use quick_xml::XmlVersion;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::Event;

use crate::error::{Result, TikaError};
use crate::java::{java_trim, lang};
use crate::mime::{Clause, Magic, MagicMatch, MediaType, MimeType, MimeTypes};

/// `MimeTypesReaderMetKeys`: element and attribute names of the
/// mime-types XML format.
pub mod keys {
    pub const MIME_INFO_TAG: &str = "mime-info";
    pub const MIME_TYPE_TAG: &str = "mime-type";
    pub const MIME_TYPE_TYPE_ATTR: &str = "type";
    pub const INTERPRETED_ATTR: &str = "interpreted";
    pub const ACRONYM_TAG: &str = "acronym";
    pub const COMMENT_TAG: &str = "_comment";
    pub const GLOB_TAG: &str = "glob";
    pub const ISREGEX_ATTR: &str = "isregex";
    pub const PATTERN_ATTR: &str = "pattern";
    pub const MAGIC_TAG: &str = "magic";
    pub const ALIAS_TAG: &str = "alias";
    pub const ALIAS_TYPE_ATTR: &str = "type";
    pub const ROOT_XML_TAG: &str = "root-XML";
    pub const SUB_CLASS_OF_TAG: &str = "sub-class-of";
    pub const SUB_CLASS_TYPE_ATTR: &str = "type";
    pub const MAGIC_PRIORITY_ATTR: &str = "priority";
    pub const MATCH_TAG: &str = "match";
    pub const MATCH_OFFSET_ATTR: &str = "offset";
    pub const MATCH_TYPE_ATTR: &str = "type";
    pub const MATCH_VALUE_ATTR: &str = "value";
    pub const MATCH_MASK_ATTR: &str = "mask";
    pub const MATCH_MINSHOULDMATCH_ATTR: &str = "minShouldMatch";
    pub const NS_URI_ATTR: &str = "namespaceURI";
    pub const LOCAL_NAME_ATTR: &str = "localName";
    pub const TIKA_LINK_TAG: &str = "tika:link";
    pub const TIKA_UTI_TAG: &str = "tika:uti";
}

use keys::*;

/// The attributes of an element (SAX `Attributes`), by qualified name.
#[derive(Debug, Default, Clone)]
pub struct Attributes(Vec<(String, String)>);

impl Attributes {
    /// `getValue(qName)`.
    pub fn get_value(&self, q_name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == q_name)
            .map(|(_, v)| v.as_str())
    }
}

/// `new SAXException(e)`: its message is the wrapped exception's.
fn sax_wrap(e: TikaError) -> TikaError {
    TikaError::sax(e.to_string()).with_source(e)
}

/// The overridable parts of `MimeTypesReader` (Java subclasses it). The
/// element callbacks run after the reader's own handling, as an override
/// that calls `super` first.
pub trait MimeTypesReaderHooks {
    fn start_element(
        &mut self,
        _reader: &mut ReaderState<'_>,
        _q_name: &str,
        _attributes: &Attributes,
    ) -> Result<()> {
        Ok(())
    }

    fn end_element(&mut self, _reader: &mut ReaderState<'_>, _q_name: &str) {}

    /// `handleMimeError`: a bad or duplicate `<mime-type>`. By default the
    /// load fails.
    fn handle_mime_error(
        &mut self,
        _input: Option<&str>,
        ex: TikaError,
        _q_name: &str,
        _attributes: &Attributes,
    ) -> Result<()> {
        Err(sax_wrap(ex))
    }

    /// `handleGlobError`: a conflicting `<glob>`. By default the load fails.
    fn handle_glob_error(
        &mut self,
        _type: &MimeType,
        _pattern: &str,
        ex: TikaError,
        _q_name: &str,
        _attributes: &Attributes,
    ) -> Result<()> {
        Err(sax_wrap(ex))
    }
}

/// The default `MimeTypesReader` behaviour.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultHooks;

impl MimeTypesReaderHooks for DefaultHooks {}

/// `MinShouldMatchVal` or a real clause, pending its nested matches.
enum Pending {
    /// The root of a `<magic>`.
    Root,
    MinShouldMatch(i32),
    Clause(Clause),
}

/// `ClauseRecord`; the parent is the record below it on the stack.
struct ClauseRecord {
    clause: Pending,
    subclauses: Option<Vec<Clause>>,
}

impl ClauseRecord {
    fn new(clause: Pending) -> Self {
        ClauseRecord {
            clause,
            subclauses: None,
        }
    }
}

/// The reader's protected state, visible to hooks.
pub struct ReaderState<'t> {
    types: &'t mut MimeTypes,
    /// The `<mime-type>` being read (Java's `type`), by its own name.
    type_: Option<MediaType>,
    priority: i32,
    /// Java's `characters`: collects text while `Some`.
    pub characters: Option<String>,
    /// `current` and its parents; empty is Java's `current == null`.
    records: Vec<ClauseRecord>,
    /// Types defined by the document being read: a later document (a
    /// custom-mimetypes.xml) may extend a type, one document may not
    /// repeat it.
    defined_in_document: HashSet<MediaType>,
}

impl ReaderState<'_> {
    /// The `<mime-type>` being read, if any.
    pub fn current_type(&self) -> Option<&MediaType> {
        self.type_.as_ref()
    }

    pub fn types(&self) -> &MimeTypes {
        self.types
    }

    fn type_mut(&mut self) -> &mut MimeType {
        let t = self.type_.as_ref().expect("inside a <mime-type>");
        self.types.mime_type_mut(t)
    }

    /// `ClauseRecord.stop()`: closes the current `<match>` into its parent.
    fn stop(&mut self) {
        let record = self
            .records
            .pop()
            .expect("NullPointerException: no current clause");
        let clause = match record.clause {
            Pending::MinShouldMatch(min) => {
                Clause::min_should_match(min, record.subclauses.unwrap_or_default())
            }
            Pending::Clause(clause) => match record.subclauses {
                None => clause,
                Some(mut subclauses) => {
                    let subclause = if subclauses.len() == 1 {
                        subclauses.pop().unwrap()
                    } else {
                        Clause::or(subclauses)
                    };
                    Clause::and(clause, subclause)
                }
            },
            Pending::Root => unreachable!("a <magic> root is never stopped"),
        };
        let parent = self
            .records
            .last_mut()
            .expect("NullPointerException: <match> outside <magic>");
        parent.subclauses.get_or_insert_with(Vec::new).push(clause);
    }
}

/// Reads mime-types XML (`tika-mimetypes.xml` format) into a `MimeTypes`.
/// Reading several documents into one database extends it.
pub struct MimeTypesReader<'t, H: MimeTypesReaderHooks = DefaultHooks> {
    pub hooks: H,
    state: ReaderState<'t>,
}

impl<'t> MimeTypesReader<'t, DefaultHooks> {
    pub fn new(types: &'t mut MimeTypes) -> Self {
        Self::with_hooks(types, DefaultHooks)
    }
}

impl<'t, H: MimeTypesReaderHooks> MimeTypesReader<'t, H> {
    pub fn with_hooks(types: &'t mut MimeTypes, hooks: H) -> Self {
        MimeTypesReader {
            hooks,
            state: ReaderState {
                types,
                type_: None,
                priority: 0,
                characters: None,
                records: vec![ClauseRecord::new(Pending::Root)],
                defined_in_document: HashSet::new(),
            },
        }
    }

    /// `read(InputStream)`. Malformed XML, or an error a handler raises,
    /// fails with `MimeTypeException("Invalid type configuration")`.
    pub fn read(&mut self, mut stream: impl Read) -> Result<()> {
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes)?;
        self.parse(&bytes)
            .map_err(|e| TikaError::mime_type("Invalid type configuration").with_source(e))
    }

    fn parse(&mut self, bytes: &[u8]) -> Result<()> {
        // Deviation: only UTF-8 documents (Java's parser honours any
        // declared encoding).
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let text = std::str::from_utf8(bytes)
            .map_err(|e| TikaError::sax(format!("Invalid UTF-8 in type configuration: {e}")))?;
        let xml_err = |e: &dyn std::fmt::Display| TikaError::sax(e.to_string());

        let mut reader = quick_xml::Reader::from_str(text);
        let config = reader.config_mut();
        config.expand_empty_elements = true;
        config.check_end_names = true;

        // startDocument()
        self.state.defined_in_document.clear();
        let mut depth = 0usize;
        let mut root_done = false;
        loop {
            match reader.read_event().map_err(|e| xml_err(&e))? {
                Event::Start(e) => {
                    if root_done {
                        return Err(TikaError::sax(
                            "The markup in the document following the root element must be \
                             well-formed.",
                        ));
                    }
                    depth += 1;
                    let q_name = <str as ToOwned>::to_owned(e.name().as_ref());
                    let mut attributes = Attributes::default();
                    for a in e.attributes() {
                        let a = a.map_err(|e| xml_err(&e))?;
                        let value = a
                            .normalized_value(XmlVersion::Implicit1_0)
                            .map_err(|e| xml_err(&e))?;
                        let key = <str as ToOwned>::to_owned(a.key.as_ref());
                        attributes.0.push((key, value.into_owned()));
                    }
                    self.start_element(&q_name, &attributes)?;
                }
                Event::End(e) => {
                    depth -= 1;
                    if depth == 0 {
                        root_done = true;
                    }
                    let q_name = <str as ToOwned>::to_owned(e.name().as_ref());
                    self.end_element(&q_name);
                }
                Event::Text(t) => {
                    let s = t.xml10_content();
                    if depth == 0 {
                        if !s.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
                            return Err(TikaError::sax("Content is not allowed in prolog."));
                        }
                    } else {
                        self.characters(&s);
                    }
                }
                Event::CData(c) => {
                    let s = c.xml10_content();
                    self.characters(&s);
                }
                Event::GeneralRef(r) => {
                    let resolved = match r.resolve_char_ref().map_err(|e| xml_err(&e))? {
                        Some(c) => c.to_string(),
                        None => {
                            let name = r.xml10_content();
                            match resolve_predefined_entity(&name) {
                                Some(s) => s.to_string(),
                                None => {
                                    return Err(TikaError::sax(format!(
                                        "The entity \"{name}\" was referenced, but not declared."
                                    )));
                                }
                            }
                        }
                    };
                    if depth > 0 {
                        self.characters(&resolved);
                    }
                }
                Event::Eof => break,
                // XML declaration, comments, processing instructions and
                // the DOCTYPE (Java resolves external entities to nothing).
                // (`Empty` never comes: empty elements are expanded.)
                Event::Empty(_)
                | Event::Decl(_)
                | Event::Comment(_)
                | Event::PI(_)
                | Event::DocType(_) => {}
            }
        }
        if depth > 0 || !root_done {
            return Err(TikaError::sax(
                "XML document structures must start and end within the same entity.",
            ));
        }
        Ok(())
    }

    fn characters(&mut self, s: &str) {
        if let Some(c) = self.state.characters.as_mut() {
            c.push_str(s);
        }
    }

    fn start_element(&mut self, q_name: &str, attributes: &Attributes) -> Result<()> {
        self.base_start_element(q_name, attributes)?;
        self.hooks
            .start_element(&mut self.state, q_name, attributes)
    }

    fn end_element(&mut self, q_name: &str) {
        self.base_end_element(q_name);
        self.hooks.end_element(&mut self.state, q_name);
    }

    fn base_start_element(&mut self, q_name: &str, attributes: &Attributes) -> Result<()> {
        let s = &mut self.state;
        let Some(type_) = s.type_.clone() else {
            if q_name == MIME_TYPE_TAG {
                let name = attributes.get_value(MIME_TYPE_TYPE_ATTR);
                let interpreted = attributes.get_value(INTERPRETED_ATTR) == Some("true");
                // Java's MediaType.parse(null) is null, so a missing name
                // fails as "null".
                let result = s.types.for_name(name.unwrap_or("null")).and_then(|mime| {
                    let t = mime.get_type().clone();
                    drop(mime);
                    s.type_ = Some(t.clone());
                    s.types.mime_type_mut(&t).set_interpreted(interpreted);
                    if !s.defined_in_document.insert(t.clone()) {
                        return Err(TikaError::mime_type(format!(
                            "Duplicate definition of {t} (as {})",
                            name.unwrap_or("null")
                        )));
                    }
                    Ok(())
                });
                if let Err(e) = result {
                    self.hooks.handle_mime_error(name, e, q_name, attributes)?;
                }
            }
            return Ok(());
        };

        match q_name {
            ALIAS_TAG => {
                let alias = attributes
                    .get_value(ALIAS_TYPE_ATTR)
                    .and_then(MediaType::parse);
                // Java puts a null alias into a ConcurrentHashMap.
                let alias = alias.expect("NullPointerException: bad <alias> type");
                s.types.add_alias(&type_, alias);
            }
            SUB_CLASS_OF_TAG => {
                let parent = attributes
                    .get_value(SUB_CLASS_TYPE_ATTR)
                    .and_then(MediaType::parse);
                let parent = parent.expect("NullPointerException: bad <sub-class-of> type");
                s.types.set_super_type(&type_, parent);
            }
            ACRONYM_TAG | COMMENT_TAG | TIKA_LINK_TAG | TIKA_UTI_TAG => {
                s.characters = Some(String::new());
            }
            GLOB_TAG => {
                if let Some(pattern) = attributes.get_value(PATTERN_ATTR) {
                    // Boolean.parseBoolean
                    let is_regex = attributes
                        .get_value(ISREGEX_ATTR)
                        .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                    if let Err(e) = s.types.add_pattern(&type_, pattern, is_regex) {
                        let mime = s.types.mime_type_mut(&type_);
                        self.hooks
                            .handle_glob_error(mime, pattern, e, q_name, attributes)?;
                    }
                }
            }
            ROOT_XML_TAG => {
                let namespace = attributes.get_value(NS_URI_ATTR);
                let name = attributes.get_value(LOCAL_NAME_ATTR);
                s.type_mut().add_root_xml(namespace, name);
            }
            MATCH_TAG => {
                let pending = if let Some(min) = attributes.get_value(MATCH_MINSHOULDMATCH_ATTR) {
                    let min = lang::parse_int(min, 10).unwrap_or_else(|e| panic!("{e}"));
                    Pending::MinShouldMatch(min)
                } else {
                    let kind = attributes.get_value(MATCH_TYPE_ATTR).unwrap_or("string");
                    Pending::Clause(Clause::Match(MagicMatch::new(
                        type_.clone(),
                        kind,
                        attributes.get_value(MATCH_OFFSET_ATTR),
                        attributes.get_value(MATCH_VALUE_ATTR),
                        attributes.get_value(MATCH_MASK_ATTR),
                    )))
                };
                s.records.push(ClauseRecord::new(pending));
            }
            MAGIC_TAG => {
                s.priority = match attributes.get_value(MAGIC_PRIORITY_ATTR) {
                    Some(v) if !v.is_empty() => {
                        lang::parse_int(v, 10).unwrap_or_else(|e| panic!("{e}"))
                    }
                    _ => 50,
                };
                s.records = vec![ClauseRecord::new(Pending::Root)];
            }
            _ => {}
        }
        Ok(())
    }

    fn base_end_element(&mut self, q_name: &str) {
        let s = &mut self.state;
        let Some(type_) = s.type_.clone() else {
            return;
        };
        let take_text = |s: &mut ReaderState<'_>| {
            let text = s
                .characters
                .take()
                .expect("NullPointerException: characters");
            java_trim(&text).to_string()
        };
        match q_name {
            MIME_TYPE_TAG => s.type_ = None,
            COMMENT_TAG => {
                let text = take_text(s);
                s.type_mut().set_description(&text);
            }
            ACRONYM_TAG => {
                let text = take_text(s);
                s.type_mut().set_acronym(&text);
            }
            TIKA_UTI_TAG => {
                let text = take_text(s);
                s.type_mut().set_uniform_type_identifier(&text);
            }
            TIKA_LINK_TAG => {
                // Deviation: Java parses the link as a java.net.URI and
                // throws IllegalArgumentException if it is not one.
                let text = take_text(s);
                s.type_mut().add_link(text);
            }
            MATCH_TAG => s.stop(),
            MAGIC_TAG => {
                let clauses = s
                    .records
                    .pop()
                    .and_then(|r| r.subclauses)
                    .expect("NullPointerException: <magic> without <match>");
                let priority = s.priority;
                let mime = s.types.mime_type_mut(&type_);
                for clause in clauses {
                    mime.add_magic(Magic::new(type_.clone(), priority, clause));
                }
                s.records.clear();
            }
            _ => {}
        }
    }
}
