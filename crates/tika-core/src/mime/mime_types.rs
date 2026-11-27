// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.MimeTypes` (the registry side; detection
//! lands with `TextDetector` and `XmlRootExtractor`).

use std::collections::HashMap;
use std::fmt;
use std::ops::Deref;
use std::sync::{Arc, LazyLock, PoisonError, RwLock, RwLockReadGuard};

use crate::error::{Result, TikaError};
use crate::mime::{
    APPLICATION_XML, Magic, MediaType, MediaTypeRegistry, MimeType, MimeTypesFactory, OCTET_STREAM,
    Patterns, TEXT_PLAIN,
};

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
    /// Types with root-XML rules, sorted (filled by `init`; read by
    /// detection, which is not ported yet).
    #[allow(dead_code)]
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
