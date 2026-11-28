// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config.ParseContextConfig` (and the
//! `ConfigReader` lookup it uses).
//!
//! Java finds a `ConfigReader` (tika-serialization) on the classpath to turn
//! a context's JSON config into a config object. tika-core has none, so, as
//! Java's tika-core alone does, JSON config for a key is an error here; a
//! config object comes from the resolved-config cache or is set on the
//! context by type.

use std::any::Any;

use crate::error::TikaError;
use crate::parser::ParseContext;

/// `getConfig(context, configKey, configClass, defaultConfig)`: the config
/// resolved for `config_key`, else (when the context has no JSON config for
/// the key) a `T` set on the context, else `default_config`. JSON config for
/// the key is a `TikaConfigException`, as no reader is available.
pub fn get_config<T: Any + Send + Sync + Clone>(
    context: Option<&ParseContext>,
    config_key: &str,
    default_config: Option<T>,
) -> Result<Option<T>, TikaError> {
    let Some(context) = context else {
        return Ok(default_config);
    };
    // per key first: a type-keyed entry may belong to another component
    // that shares this config type
    if let Some(resolved) = context.get_resolved_config::<T>(config_key) {
        return Ok(Some((*resolved).clone()));
    }
    if !context.has_json_config(config_key) {
        // no JSON for this key: honor a programmatic, type-keyed override
        return Ok(context.get::<T>().cloned().or(default_config));
    }
    Err(TikaError::config(format!(
        "ParseContext contains JSON configuration for '{config_key}' \
         but tika-serialization is missing or failed to load. \
         This means your runtime configuration will be ignored. \
         To fix: add tika-serialization as a dependency."
    )))
}

/// `hasConfig(context, configKey)`: whether JSON config exists for the key.
pub fn has_config(context: Option<&ParseContext>, config_key: &str) -> bool {
    context.is_some_and(|c| c.has_json_config(config_key))
}

/// `isConfigDeserializerAvailable()`: never in tika-core.
pub fn is_config_deserializer_available() -> bool {
    false
}
