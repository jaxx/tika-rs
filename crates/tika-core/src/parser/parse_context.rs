// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.ParseContext`.

use std::any::{Any, TypeId, type_name};
use std::fmt;
use std::sync::Arc;

use indexmap::IndexMap;

use crate::config::JsonConfig;
use crate::metadata::{Metadata, MetadataWriteLimiterFactory};

type Shared = Arc<dyn Any + Send + Sync>;

#[derive(Clone)]
struct Entry {
    name: &'static str,
    value: Shared,
}

/// Objects passed down a parse, keyed by type, plus named JSON configs and
/// the objects resolved from them.
///
/// Java keys by `Class`; here the key is the Rust type `T`. An interface
/// key (`context.set(Parser.class, impl)`) is the trait-object handle type,
/// e.g. `Arc<dyn MetadataWriteLimiterFactory>`. Values are shared (`Arc`),
/// as Java shares references: [`copy_from`](Self::copy_from) and `Clone`
/// copy handles, not objects.
#[derive(Clone, Default)]
pub struct ParseContext {
    context: IndexMap<TypeId, Entry>,
    json_configs: IndexMap<String, JsonConfig>,
    resolved_configs: IndexMap<String, IndexMap<TypeId, Shared>>,
}

impl ParseContext {
    pub fn new() -> Self {
        Self::default()
    }

    /// `set(Class<T>, T)`; `None` removes the entry.
    pub fn set<T: Any + Send + Sync>(&mut self, value: Option<T>) {
        self.set_arc(value.map(Arc::new));
    }

    /// [`set`](Self::set) with a value already shared elsewhere.
    pub fn set_arc<T: Any + Send + Sync>(&mut self, value: Option<Arc<T>>) {
        match value {
            Some(v) => {
                self.context.insert(
                    TypeId::of::<T>(),
                    Entry {
                        name: type_name::<T>(),
                        value: v,
                    },
                );
            }
            None => {
                self.context.shift_remove(&TypeId::of::<T>());
            }
        }
    }

    /// `get(Class<T>)`.
    pub fn get<T: Any + Send + Sync>(&self) -> Option<&T> {
        self.context
            .get(&TypeId::of::<T>())
            .and_then(|e| e.value.downcast_ref::<T>())
    }

    /// [`get`](Self::get) as a shared handle.
    pub fn get_arc<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        self.context
            .get(&TypeId::of::<T>())
            .and_then(|e| e.value.clone().downcast::<T>().ok())
    }

    /// `get(Class<T>, T defaultValue)`.
    pub fn get_or<'a, T: Any + Send + Sync>(&'a self, default: &'a T) -> &'a T {
        self.get::<T>().unwrap_or(default)
    }

    /// `setJsonConfig(name, config)`; `None` removes it and its resolved
    /// objects.
    pub fn set_json_config(&mut self, name: &str, config: Option<JsonConfig>) {
        match config {
            Some(c) => {
                self.json_configs.insert(name.to_string(), c);
            }
            None => {
                self.json_configs.shift_remove(name);
                self.resolved_configs.shift_remove(name);
            }
        }
    }

    /// `setJsonConfig(name, json)` / `setJsonConfig(name, json, trusted)`.
    pub fn set_json_config_str(&mut self, name: &str, json: Option<&str>, trusted: bool) {
        let config = json.map(|j| {
            if trusted {
                JsonConfig::trusted(j)
            } else {
                JsonConfig::new(j)
            }
        });
        self.set_json_config(name, config);
    }

    pub fn get_json_config(&self, name: &str) -> Option<&JsonConfig> {
        self.json_configs.get(name)
    }

    /// `getJsonConfigs()` (read-only view).
    pub fn json_configs(&self) -> &IndexMap<String, JsonConfig> {
        &self.json_configs
    }

    pub fn has_json_config(&self, name: &str) -> bool {
        self.json_configs.contains_key(name)
    }

    /// `getResolvedConfig(name)`: any one object resolved under `name`
    /// (the first stored; Java's pick from a `HashMap` is unspecified).
    pub fn get_resolved_config_any(&self, name: &str) -> Option<Shared> {
        self.resolved_configs
            .get(name)
            .and_then(|by_type| by_type.values().next().cloned())
    }

    /// `getResolvedConfig(name, Class<T>)`.
    pub fn get_resolved_config<T: Any + Send + Sync>(&self, name: &str) -> Option<Arc<T>> {
        self.resolved_configs
            .get(name)
            .and_then(|by_type| by_type.get(&TypeId::of::<T>()))
            .and_then(|v| v.clone().downcast::<T>().ok())
    }

    /// `setResolvedConfig(name, configClass, config)`; `None` removes that
    /// type's entry (and the name once it has none left).
    pub fn set_resolved_config<T: Any + Send + Sync>(
        &mut self,
        name: &str,
        config: Option<Arc<T>>,
    ) {
        match config {
            Some(c) => {
                self.resolved_configs
                    .entry(name.to_string())
                    .or_default()
                    .insert(TypeId::of::<T>(), c);
            }
            None => {
                if let Some(by_type) = self.resolved_configs.get_mut(name) {
                    by_type.shift_remove(&TypeId::of::<T>());
                    if by_type.is_empty() {
                        self.resolved_configs.shift_remove(name);
                    }
                }
            }
        }
    }

    /// `setResolvedConfig(name, null)`: drops everything resolved under
    /// `name`.
    pub fn remove_resolved_configs(&mut self, name: &str) {
        self.resolved_configs.shift_remove(name);
    }

    /// `isEmpty()`: no typed objects and no JSON configs.
    pub fn is_empty(&self) -> bool {
        self.context.is_empty() && self.json_configs.is_empty()
    }

    /// `copyFrom(source)`: overlay `source` on this context. A JSON config
    /// that `source` overrides drops what was resolved from the old one;
    /// `source`'s own resolved objects are then copied per type.
    pub fn copy_from(&mut self, source: &ParseContext) {
        for (k, v) in &source.context {
            self.context.insert(*k, v.clone());
        }
        for (name, config) in &source.json_configs {
            self.json_configs.insert(name.clone(), config.clone());
            self.resolved_configs.shift_remove(name);
        }
        for (name, by_type) in &source.resolved_configs {
            let target = self.resolved_configs.entry(name.clone()).or_default();
            for (k, v) in by_type {
                target.insert(*k, v.clone());
            }
        }
    }

    /// `newMetadata()` = `Metadata.newInstance(this)`.
    pub fn new_metadata(&self) -> Metadata {
        Metadata::new_instance(Some(self))
    }

    /// `getContextMap()` keys: the type names of the stored objects.
    pub fn context_type_names(&self) -> Vec<&'static str> {
        self.context.values().map(|e| e.name).collect()
    }
}

/// Java `equals`: the same objects (reference identity, as most context
/// objects do not override `equals`) under the same types, and equal JSON
/// configs.
impl PartialEq for ParseContext {
    fn eq(&self, other: &Self) -> bool {
        self.context.len() == other.context.len()
            && self.context.iter().all(|(k, e)| {
                other
                    .context
                    .get(k)
                    .is_some_and(|o| Arc::ptr_eq(&e.value, &o.value))
            })
            && self.json_configs.len() == other.json_configs.len()
            && self
                .json_configs
                .iter()
                .all(|(k, v)| other.json_configs.get(k) == Some(v))
    }
}

impl fmt::Debug for ParseContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseContext")
            .field("context", &self.context_type_names())
            .field("jsonConfigs", &self.json_configs)
            .finish()
    }
}

/// The write-limiter factory key: `context.set(MetadataWriteLimiterFactory.class, f)`.
pub type WriteLimiterFactory = Arc<dyn MetadataWriteLimiterFactory>;
