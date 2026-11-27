// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.MediaTypeRegistry`.

use std::collections::{BTreeSet, HashMap};

use super::media_type::{
    APPLICATION_XML, APPLICATION_ZIP, EMPTY, MediaType, OCTET_STREAM, TEXT_PLAIN,
};

/// Known media types, their aliases and their type hierarchy.
///
/// Built once (mutation needs `&mut`), then shared read-only — replaces
/// Java's concurrent maps.
#[derive(Debug, Default, Clone)]
pub struct MediaTypeRegistry {
    /// alias-or-canonical → canonical
    registry: HashMap<MediaType, MediaType>,
    /// type → explicit supertype
    inheritance: HashMap<MediaType, MediaType>,
}

impl MediaTypeRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// All canonical types, sorted.
    /// `getDefaultRegistry()`: the registry of
    /// `MimeTypes::get_default_mime_types()`.
    pub fn get_default_registry() -> crate::mime::RegistryRef<'static> {
        crate::mime::MimeTypes::get_default_mime_types().get_media_type_registry()
    }

    pub fn types(&self) -> BTreeSet<MediaType> {
        self.registry.values().cloned().collect()
    }

    /// Aliases of a canonical type, sorted.
    pub fn aliases(&self, type_: &MediaType) -> BTreeSet<MediaType> {
        self.registry
            .iter()
            .filter(|(k, v)| *v == type_ && *k != type_)
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// Types whose explicit supertype is `type_`, sorted.
    pub fn child_types(&self, type_: &MediaType) -> BTreeSet<MediaType> {
        self.inheritance
            .iter()
            .filter(|(_, v)| *v == type_)
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub fn add_type(&mut self, type_: MediaType) {
        self.registry.insert(type_.clone(), type_);
    }

    pub fn add_alias(&mut self, type_: MediaType, alias: MediaType) {
        self.registry.insert(alias, type_);
    }

    pub fn add_super_type(&mut self, type_: MediaType, supertype: MediaType) {
        self.inheritance.insert(type_, supertype);
    }

    /// Resolve aliases to the canonical type, keeping parameters.
    pub fn normalize(&self, type_: &MediaType) -> MediaType {
        match self.registry.get(&type_.base_type()) {
            None => type_.clone(),
            Some(canonical) if type_.has_parameters() => {
                canonical.with_parameters(type_.parameters().iter().map(|(k, v)| (k, v.clone())))
            }
            Some(canonical) => canonical.clone(),
        }
    }

    /// `a` is a strict subtype of `b`.
    pub fn is_specialization_of(&self, a: &MediaType, b: &MediaType) -> bool {
        self.supertype(a)
            .is_some_and(|s| self.is_instance_of(&s, b))
    }

    /// `a` equals `b` or is a subtype of it.
    pub fn is_instance_of(&self, a: &MediaType, b: &MediaType) -> bool {
        a == b || self.is_specialization_of(a, b)
    }

    /// Java `isInstanceOf(String, MediaType)`; unparsable `a` → `false`.
    pub fn is_instance_of_str(&self, a: &str, b: &MediaType) -> bool {
        MediaType::parse(a).is_some_and(|t| self.is_instance_of(&self.normalize(&t), b))
    }

    /// Supertype of `type_`: the explicit one if registered, else the
    /// implicit rules below, `None` only for `application/octet-stream`.
    pub fn supertype(&self, type_: &MediaType) -> Option<MediaType> {
        if let Some(s) = self.inheritance.get(type_) {
            Some(s.clone())
        } else if type_.has_parameters() {
            Some(type_.base_type())
        } else if type_.subtype().ends_with("+xml") {
            Some(APPLICATION_XML.clone())
        } else if type_.subtype().ends_with("+zip") {
            Some(APPLICATION_ZIP.clone())
        } else if type_.type_() == "text" && *type_ != *TEXT_PLAIN {
            Some(TEXT_PLAIN.clone())
        // Java quirk kept: tests the *top-level* type for "empty".
        } else if type_.type_().contains("empty") && *type_ != *EMPTY {
            Some(EMPTY.clone())
        } else if *type_ != *OCTET_STREAM {
            Some(OCTET_STREAM.clone())
        } else {
            None
        }
    }
}
