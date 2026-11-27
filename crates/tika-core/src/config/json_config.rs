// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config.JsonConfig`.

/// Raw JSON for a component, set by name in a
/// [`ParseContext`](crate::parser::ParseContext). Untrusted unless built
/// with [`JsonConfig::trusted`] (an operator's own config).
///
/// Java's interface (any `json()`/`trusted()` implementation) is a value
/// type here; equality compares the JSON and the flag.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct JsonConfig {
    json: String,
    trusted: bool,
}

impl JsonConfig {
    pub fn new(json: impl Into<String>) -> Self {
        JsonConfig {
            json: json.into(),
            trusted: false,
        }
    }

    /// `JsonConfig.trusted(json)`.
    pub fn trusted(json: impl Into<String>) -> Self {
        JsonConfig {
            json: json.into(),
            trusted: true,
        }
    }

    pub fn json(&self) -> &str {
        &self.json
    }

    /// Java `trusted()`.
    pub fn is_trusted(&self) -> bool {
        self.trusted
    }
}
