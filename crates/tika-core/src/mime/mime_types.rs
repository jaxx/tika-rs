// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.MimeTypes` (the registry side; detection
//! lands with `TextDetector` and `XmlRootExtractor`).

use std::collections::HashMap;
use std::fmt;
use std::io::{self, Read};
use std::ops::Deref;
use std::sync::{Arc, LazyLock, PoisonError, RwLock, RwLockReadGuard};

use crate::detect::{
    Detector, TextDetector, TextStatistics, XmlRootExtractor, text_binary_classifier,
};
use crate::error::{Result, TikaError};
use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::java::net::JavaUri;
use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::mime::{
    APPLICATION_XML, Magic, MediaType, MediaTypeRegistry, MimeType, MimeTypesFactory, OCTET_STREAM,
    Patterns, TEXT_HTML, TEXT_PLAIN,
};
use crate::parser::ParseContext;

/// `MimeTypes.OCTET_STREAM`.
pub const OCTET_STREAM_NAME: &str = "application/octet-stream";
/// `MimeTypes.PLAIN_TEXT`.
pub const PLAIN_TEXT: &str = "text/plain";
/// `MimeTypes.XML`.
pub const XML: &str = "application/xml";

/// The mime-types database: every known `MimeType`, the media type
/// registry (aliases and hierarchy), the file name patterns, and the
/// magics sorted for detection.
///
/// Built through `MimeTypesFactory` / `MimeTypesReader` (`&mut self`),
/// then shared. `for_name` may still add a type to a shared instance (as
/// Java's does), so the types and the registry sit behind a lock.
pub struct MimeTypes {
    state: RwLock<TypeState>,
    patterns: Patterns,
    /// All magics, sorted (filled by `init`).
    magics: Vec<Magic>,
    /// Types with root-XML rules, sorted (filled by `init`).
    xmls: Vec<Arc<MimeType>>,
}

#[derive(Default)]
struct TypeState {
    registry: MediaTypeRegistry,
    /// Every `MimeType`, once; `index` maps raw and normalized names to it.
    arena: Vec<Arc<MimeType>>,
    index: HashMap<MediaType, usize>,
}

impl TypeState {
    /// `add(type)`: registers the type under its own name. (Java also
    /// indexes the type's magics and root-XML rules here, but `add` only
    /// ever sees new, empty types; `init` indexes the rest.)
    fn add(&mut self, mime: MimeType) -> usize {
        let t = mime.get_type().clone();
        self.registry.add_type(t.clone());
        let i = self.arena.len();
        self.arena.push(Arc::new(mime));
        self.index.insert(t, i);
        i
    }

    fn get(&self, t: &MediaType) -> Option<&Arc<MimeType>> {
        self.index.get(t).map(|&i| &self.arena[i])
    }
}

/// A read view of `MimeTypes`' registry (`getMediaTypeRegistry()`).
pub struct RegistryRef<'a>(RwLockReadGuard<'a, TypeState>);

impl Deref for RegistryRef<'_> {
    type Target = MediaTypeRegistry;
    fn deref(&self) -> &MediaTypeRegistry {
        &self.0.registry
    }
}

impl fmt::Debug for MimeTypes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MimeTypes")
            .field("types", &self.read().arena.len())
            .field("magics", &self.magics.len())
            .finish()
    }
}

impl Default for MimeTypes {
    fn default() -> Self {
        Self::new()
    }
}

static DEFAULT_TYPES: LazyLock<MimeTypes> = LazyLock::new(|| {
    MimeTypesFactory::create_default().unwrap_or_else(|e| {
        if e.is_io_exception() {
            panic!("Unable to read the default media type registry: {e}")
        } else {
            panic!("Unable to parse the default media type registry: {e}")
        }
    })
});

fn invalid_name(name: &str) -> TikaError {
    TikaError::mime_type(format!("Invalid media type name: {name}"))
}

impl MimeTypes {
    /// An empty database holding only `application/octet-stream`,
    /// `text/plain` and `application/xml`.
    pub fn new() -> Self {
        let mut state = TypeState::default();
        state.add(MimeType::new(OCTET_STREAM.clone()));
        state.add(MimeType::new(TEXT_PLAIN.clone()));
        state.add(MimeType::new(APPLICATION_XML.clone()));
        MimeTypes {
            state: RwLock::new(state),
            patterns: Patterns::new(),
            magics: Vec::new(),
            xmls: Vec::new(),
        }
    }

    /// `getDefaultMimeTypes()`: the bundled `tika-mimetypes.xml` plus the
    /// file named by the `TIKA_CUSTOM_MIMETYPES` environment variable,
    /// loaded once. Panics like Java's `RuntimeException` if they fail to
    /// load.
    pub fn get_default_mime_types() -> &'static MimeTypes {
        &DEFAULT_TYPES
    }

    fn read(&self) -> RwLockReadGuard<'_, TypeState> {
        self.state.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn state_mut(&mut self) -> &mut TypeState {
        self.state.get_mut().unwrap_or_else(PoisonError::into_inner)
    }

    /// `getMimeType(String name)` (deprecated in Java): the type for a
    /// resource name, trying it as given and then lower-cased; the root
    /// type (`application/octet-stream`) if no pattern matches.
    pub fn get_mime_type(&self, name: &str) -> Arc<MimeType> {
        let state = self.read();
        let found = self
            .patterns
            .matches(name)
            .or_else(|| self.patterns.matches(&name.to_lowercase()))
            .unwrap_or(&OCTET_STREAM);
        state
            .get(found)
            .expect("a pattern's type is registered")
            .clone()
    }

    /// `forName(name)`: the registered type for a name or alias, or a new
    /// one added to this database. Fails on an unparseable name.
    pub fn for_name(&self, name: &str) -> Result<Arc<MimeType>> {
        let t = MediaType::parse(name).ok_or_else(|| invalid_name(name))?;
        let normalised = {
            let state = self.read();
            let normalised = state.registry.normalize(&t);
            if let Some(mime) = state.get(&normalised) {
                return Ok(mime.clone());
            }
            normalised
        };
        let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
        // Double check it didn't already get added while we were waiting
        // for the lock.
        if let Some(mime) = state.get(&normalised) {
            return Ok(mime.clone());
        }
        let i = state.add(MimeType::new(t));
        // add() indexed the raw type; index the normalized key too.
        state.index.entry(normalised).or_insert(i);
        Ok(state.arena[i].clone())
    }

    /// `getRegisteredMimeType(name)`: like `for_name` but never adds; a
    /// name with unknown parameters falls back to its base type.
    pub fn get_registered_mime_type(&self, name: &str) -> Result<Option<Arc<MimeType>>> {
        let t = MediaType::parse(name).ok_or_else(|| invalid_name(name))?;
        let state = self.read();
        let normalised = state.registry.normalize(&t);
        if let Some(mime) = state.get(&normalised) {
            return Ok(Some(mime.clone()));
        }
        if normalised.has_parameters() {
            return Ok(state.get(&normalised.base_type()).cloned());
        }
        Ok(None)
    }

    /// `setSuperType(type, parent)`.
    pub fn set_super_type(&mut self, type_: &MediaType, parent: MediaType) {
        self.state_mut()
            .registry
            .add_super_type(type_.clone(), parent);
    }

    /// `addAlias(type, alias)`.
    pub fn add_alias(&mut self, type_: &MediaType, alias: MediaType) {
        self.state_mut().registry.add_alias(type_.clone(), alias);
    }

    /// `addPattern(type, pattern, isRegex)`. `type_` names a type of this
    /// database (Java takes the `MimeType` object itself); panics if it
    /// is not registered.
    pub fn add_pattern(&mut self, type_: &MediaType, pattern: &str, is_regex: bool) -> Result<()> {
        let TypeState {
            registry,
            arena,
            index,
        } = self.state.get_mut().unwrap_or_else(PoisonError::into_inner);
        let i = *index
            .get(type_)
            .unwrap_or_else(|| panic!("{type_} is not registered"));
        let mime = Arc::make_mut(&mut arena[i]);
        self.patterns.add_with(pattern, is_regex, mime, registry)
    }

    /// `getMediaTypeRegistry()`.
    pub fn get_media_type_registry(&self) -> RegistryRef<'_> {
        RegistryRef(self.read())
    }

    /// `getMinLength()`: how many leading bytes detection reads. Large
    /// enough for XML root elements after comments and DTDs.
    pub fn get_min_length(&self) -> usize {
        64 * 1024
    }

    /// The sorted magics (a private field in Java, read by
    /// `MimeTypesReaderTest` through reflection).
    #[doc(hidden)]
    pub fn magics(&self) -> &[Magic] {
        &self.magics
    }

    /// The registered type stored under `t` (its own name), for in-place
    /// edits by the reader.
    pub(crate) fn mime_type_mut(&mut self, t: &MediaType) -> &mut MimeType {
        let state = self.state_mut();
        let i = *state
            .index
            .get(t)
            .unwrap_or_else(|| panic!("{t} is not registered"));
        Arc::make_mut(&mut state.arena[i])
    }

    /// `init()`: indexes every type's magics and root-XML rules and sorts
    /// them. A type indexed under two names (a raw and a normalized one)
    /// is visited twice, as in Java.
    pub(crate) fn init(&mut self) {
        let state = self.state.get_mut().unwrap_or_else(PoisonError::into_inner);
        for &i in state.index.values() {
            let mime = &state.arena[i];
            self.magics.extend(mime.get_magics().iter().cloned());
            if mime.has_root_xml() {
                self.xmls.push(mime.clone());
            }
        }
        self.magics.sort();
        self.xmls.sort();
    }
}

/// `text/x-tika-text-based-message`: a message type whose magic is the
/// verdict over a text name hint.
static TEXT_BASED_MESSAGE: LazyLock<MediaType> =
    LazyLock::new(|| MediaType::parse("text/x-tika-text-based-message").unwrap());

/// Below this share of control bytes (percent), a text glob still wins
/// over binary-looking content.
const BINARY_CONTROL_PERCENT: i64 = 5;
const MIN_TEXT_BEFORE_NUL_TAIL: usize = 128;

/// Controls that text may contain: tab, LF, form feed, CR, escape.
fn safe_control(c: u32) -> bool {
    matches!(c, 0x09 | 0x0A | 0x0C | 0x0D | 0x1B)
}

fn starts_with_utf8_bom(data: &[u8]) -> bool {
    data.len() > 3 && data.starts_with(&[0xEF, 0xBB, 0xBF])
}

/// The data without a trailing run of NULs, if at least
/// `MIN_TEXT_BEFORE_NUL_TAIL` bytes precede it and they hold a newline
/// (a zero-filled log); otherwise the data as is.
fn without_nul_tail(data: &[u8]) -> &[u8] {
    let mut end = data.len();
    while end > 0 && data[end - 1] == 0 {
        end -= 1;
    }
    if end == data.len() || end < MIN_TEXT_BEFORE_NUL_TAIL {
        return data;
    }
    if data[..end].contains(&b'\n') {
        &data[..end]
    } else {
        data
    }
}

/// Whether the data reads as UTF-16 text (script-agnostic: only that the
/// code units are plausible characters, under 2% bad).
fn decodes_as_utf16(data: &[u8], big_endian: bool) -> bool {
    let units = data.len() / 2;
    let mut bad = 0i64;
    let mut pending_high = false;
    for i in 0..units {
        let a = u32::from(data[2 * i]);
        let b = u32::from(data[2 * i + 1]);
        let c = if big_endian { a << 8 | b } else { b << 8 | a };
        let low = (0xDC00..=0xDFFF).contains(&c);
        if pending_high {
            pending_high = false;
            if low {
                continue;
            }
            bad += 1;
        }
        if (0xD800..=0xDBFF).contains(&c) {
            pending_high = true;
        } else if low
            || c == 0xFFFE
            || c == 0xFFFF
            || (c < 0x20 && !safe_control(c))
            || (0x7F..0xA0).contains(&c)
        {
            bad += 1;
        }
    }
    units > 0 && bad * 100 < units as i64 * 2
}

fn decodes_as_utf32(data: &[u8], big_endian: bool) -> bool {
    let units = data.len() / 4;
    let mut bad = 0i64;
    for i in 0..units {
        let w = [
            data[4 * i],
            data[4 * i + 1],
            data[4 * i + 2],
            data[4 * i + 3],
        ];
        // Java builds a signed int
        let cp = if big_endian {
            i32::from_be_bytes(w)
        } else {
            i32::from_le_bytes(w)
        };
        if !(0..=0x10FFFF).contains(&cp)
            || (0xD800..=0xDFFF).contains(&cp)
            || (cp & 0xFFFE) == 0xFFFE
            || (cp < 0x20 && !safe_control(cp as u32))
            || (0x7F..0xA0).contains(&cp)
        {
            bad += 1;
        }
    }
    units > 0 && bad * 100 < units as i64 * 2
}

/// Content with no magic that is not text: enough unsafe control bytes
/// and not plausible UTF-16 or UTF-32.
fn looks_binary(data: &[u8]) -> bool {
    let data = without_nul_tail(data);
    if data.is_empty() {
        return false;
    }
    let control = data
        .iter()
        .filter(|&&b| b < 0x20 && !safe_control(u32::from(b)))
        .count() as i64;
    if control * 100 < data.len() as i64 * BINARY_CONTROL_PERCENT {
        return false;
    }
    !decodes_as_utf16(data, false)
        && !decodes_as_utf16(data, true)
        && !decodes_as_utf32(data, false)
        && !decodes_as_utf32(data, true)
}

/// `readMagicHeader(stream, maxBytes)`: up to `max_bytes` bytes, fewer at
/// the end of the stream.
pub(crate) fn read_magic_header(
    stream: &mut TikaInputStream,
    max_bytes: usize,
) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0u8; max_bytes];
    let mut total = 0;
    while total < max_bytes {
        let n = stream.read(&mut bytes[total..])?;
        if n == 0 {
            break;
        }
        total += n;
    }
    bytes.truncate(total);
    Ok(bytes)
}

impl MimeTypes {
    /// The registered type for a media type, if any.
    fn registered(&self, t: &MediaType) -> Option<Arc<MimeType>> {
        self.read().get(t).cloned()
    }

    fn root_type(&self) -> Arc<MimeType> {
        self.registered(&OCTET_STREAM)
            .expect("root type is registered")
    }

    fn text_type(&self) -> Arc<MimeType> {
        self.registered(&TEXT_PLAIN)
            .expect("text type is registered")
    }

    /// Java's `htmlMimeType`: a detached `text/html` (not registered by the
    /// constructor); only its media type is ever used.
    fn html_type(&self) -> Arc<MimeType> {
        Arc::new(MimeType::new(TEXT_HTML.clone()))
    }

    /// The `MimeType` a magic belongs to.
    fn magic_type(&self, magic: &Magic) -> Arc<MimeType> {
        self.registered(magic.get_type())
            .expect("a magic's type is registered")
    }

    /// `getMimeType(byte[])`: the types the leading bytes suggest, best
    /// first. Package-private in Java.
    pub fn get_mime_types_for_bytes(&self, data: &[u8]) -> Vec<Arc<MimeType>> {
        if data.is_empty() {
            // TIKA-483
            return vec![self.root_type()];
        }
        // A UTF-8 BOM in front of binary magic (a server prepending one)
        // is not text.
        if starts_with_utf8_bom(data)
            && let Some(after_bom) = self.binary_magic_after_bom(data)
        {
            return after_bom;
        }
        let mut result = self.match_magics(data);
        if !result.is_empty() {
            for slot in result.iter_mut() {
                let name = slot.get_name();
                // For generic XML (or possibly XHTML), match the root
                // element against known types.
                if name == XML || name == "text/html" {
                    match XmlRootExtractor::new().extract_root_element(data) {
                        Some(root) => {
                            if let Some(t) = self.xmls.iter().find(|t| {
                                t.matches_xml(Some(&root.namespace_uri), Some(&root.local_part))
                            }) {
                                *slot = t.clone();
                            }
                        }
                        None if name == XML => {
                            // XML magic outranks HTML magic, so this may
                            // be HTML that is not well-formed XML
                            // (TIKA-2419); otherwise downgrade to text.
                            let is_html = self
                                .magics
                                .iter()
                                .filter(|m| *m.get_type() == *TEXT_HTML)
                                .any(|m| m.eval(data));
                            *slot = if is_html {
                                self.html_type()
                            } else {
                                self.text_type()
                            };
                        }
                        None => {}
                    }
                }
            }
            return result;
        }
        let content = without_nul_tail(data);
        if content.len() >= text_binary_classifier::MIN_LENGTH {
            return vec![if text_binary_classifier::is_text(content) {
                self.text_type()
            } else {
                self.root_type()
            }];
        }
        // too short for the classifier: plain text only if no control
        // bytes are found
        let detector = TextDetector::with_bytes_to_test(self.get_min_length());
        let mut tis = TikaInputStream::from_bytes(content.to_vec());
        let detected = detector.detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new());
        match detected.ok().map(|t| self.for_name(&t.to_string())) {
            Some(Ok(t)) => vec![t],
            _ => vec![self.root_type()],
        }
    }

    fn match_magics(&self, data: &[u8]) -> Vec<Arc<MimeType>> {
        let mut result = Vec::with_capacity(1);
        let mut current_priority = -1;
        for magic in &self.magics {
            if current_priority > 0 && current_priority > magic.get_priority() {
                break;
            }
            if magic.eval(data) {
                result.push(self.magic_type(magic));
                current_priority = magic.get_priority();
            }
        }
        result
    }

    /// Magic of a non-text type matched after the BOM, provided the rest
    /// does not read as text.
    fn binary_magic_after_bom(&self, data: &[u8]) -> Option<Vec<Arc<MimeType>>> {
        let rest = &data[3..];
        let result = self.match_magics(rest);
        if result.is_empty() || result.iter().any(|t| self.is_text_based(t)) {
            return None;
        }
        let mut stats = TextStatistics::new();
        stats.add_data(rest);
        if stats.is_mostly_ascii() || stats.looks_like_utf8() {
            return None;
        }
        Some(result)
    }

    fn is_text_based(&self, t: &MimeType) -> bool {
        *TEXT_PLAIN == *t.get_type()
            || self
                .read()
                .registry
                .is_specialization_of(t.get_type(), &TEXT_PLAIN)
    }

    fn is_root(&self, possible: &[Arc<MimeType>]) -> bool {
        possible.len() == 1 && *possible[0].get_type() == *OCTET_STREAM
    }

    fn apply_hint(
        &self,
        possible: Option<Vec<Arc<MimeType>>>,
        hint: Arc<MimeType>,
    ) -> Option<Vec<Arc<MimeType>>> {
        let Some(possible) = possible.filter(|p| !p.is_empty()) else {
            return Some(vec![hint]);
        };
        let state = self.read();
        let registry = &state.registry;
        for t in &possible {
            if hint == *t {
                return Some(vec![hint]);
            }
            // a message type's magic is the verdict: prose named .emlx is
            // not mail, though prose named .java is still java source
            if registry.is_specialization_of(hint.get_type(), t.get_type())
                && !(*TEXT_PLAIN == *t.get_type()
                    && registry.is_specialization_of(hint.get_type(), &TEXT_BASED_MESSAGE))
            {
                return Some(vec![hint]);
            }
        }
        // Hint didn't help, sorry
        Some(possible)
    }

    /// The last path segment of a resource name, as Java takes it through
    /// `java.net.URI`, and whether the name is an http(s) URL.
    pub(crate) fn resource_name_hint(resource_name: &str) -> (Option<String>, bool) {
        // A space guarantees URISyntaxException.
        if resource_name.contains(' ') {
            return (Some(resource_name.to_string()), false);
        }
        match JavaUri::parse(resource_name) {
            Ok(uri) => {
                let is_http = uri.scheme.as_deref().is_some_and(|s| s.starts_with("http"));
                let name = uri.path.and_then(|path| {
                    let slash = path.rfind('/').map_or(0, |i| i + 1);
                    (slash < path.len()).then(|| path[slash..].to_string())
                });
                (name, is_http)
            }
            Err(_) => (Some(resource_name.to_string()), false),
        }
    }

    fn detect_with(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &Metadata,
    ) -> io::Result<MediaType> {
        let mut possible: Option<Vec<Arc<MimeType>>> = None;
        // content with no magic that is not text: a text type from a name
        // or header can't win
        let mut binary_content = false;

        if let Some(tis) = tis {
            let mut to_read = self.get_min_length();
            // Only a measured length may shrink the read: a lying declared
            // Content-Length would silently truncate the magic prefix.
            if tis.has_reliable_length() {
                let known = tis.get_length()? - tis.get_position();
                if known >= 0 && (known as u64) < to_read as u64 {
                    to_read = known as usize;
                }
            }
            tis.mark(self.get_min_length());
            let prefix = read_magic_header(tis, to_read);
            // Java: finally { tis.reset(); } -- a failing reset wins
            tis.reset()?;
            let prefix = prefix?;
            let types = self.get_mime_types_for_bytes(&prefix);
            binary_content = self.is_root(&types) && looks_binary(&prefix);
            possible = Some(types);
        }

        if let Some(resource_name) = metadata.get(&*tika_core_properties::RESOURCE_NAME_KEY) {
            let (name, is_http) = Self::resource_name_hint(resource_name);
            if let Some(name) = name {
                let hint = self.get_mime_type(&name);
                // A server-side script name says nothing about the
                // response.
                if !(is_http && hint.is_interpreted())
                    && !(binary_content && self.is_text_based(&hint))
                {
                    possible = self.apply_hint(possible, hint);
                }
            }
        }

        if let Some(type_name) = metadata.get(&*http_headers::CONTENT_TYPE) {
            // a malformed type name is ignored
            if let Ok(hint) = self.for_name(type_name)
                && !(binary_content && self.is_text_based(&hint))
            {
                possible = self.apply_hint(possible, hint);
            }
        }

        Ok(match possible {
            Some(p) if !p.is_empty() => p[0].get_type().clone(),
            _ => OCTET_STREAM.clone(),
        })
    }
}

impl Detector for MimeTypes {
    /// Magic on the first `get_min_length()` bytes, refined by the root
    /// XML element, then the resource name and `Content-Type` hints.
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        self.detect_with(tis, metadata)
    }
}

/// The shared default types, or a caller's own (Java shares one
/// `MimeTypes` object either way).
#[derive(Debug, Clone)]
pub(crate) enum MimeTypesHandle {
    Default(&'static MimeTypes),
    Own(Arc<MimeTypes>),
}

impl std::ops::Deref for MimeTypesHandle {
    type Target = MimeTypes;
    fn deref(&self) -> &MimeTypes {
        match self {
            MimeTypesHandle::Default(t) => t,
            MimeTypesHandle::Own(t) => t,
        }
    }
}
