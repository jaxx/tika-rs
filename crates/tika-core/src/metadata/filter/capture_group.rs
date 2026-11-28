// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.filter.CaptureGroupMetadataFilter`.

use super::{MetadataFilterBase, base_filter};
use crate::error::TikaError;
use crate::java::regex::JavaRegex;
use crate::metadata::Metadata;
use crate::utils::string_utils::is_blank;

/// Java `CaptureGroupMetadataFilter.Config`. `None` is Java's `null`.
#[derive(Debug, Clone, Default)]
pub struct CaptureGroupMetadataFilterConfig {
    pub regex: Option<String>,
    pub source_field: Option<String>,
    pub target_field: Option<String>,
}

/// Runs a regex over the first value of `sourceField`; on a match, sets
/// `targetField` to the first group of the first match (overwriting it;
/// a group that took no part removes it, as Java's `set(name, null)`). No
/// match, or a blank or missing source, is a no-op.
#[derive(Debug, Default)]
pub struct CaptureGroupMetadataFilter {
    regex_string: Option<String>,
    regex: Option<JavaRegex>,
    source_field: Option<String>,
    target_field: Option<String>,
}

fn compile(regex: Option<&str>) -> Result<JavaRegex, TikaError> {
    // Java: Pattern.compile(null) is a NullPointerException
    let regex = regex.expect("regex is null");
    JavaRegex::new(regex).map_err(|e| TikaError::config("Couldn't parse regex").with_source(e))
}

impl CaptureGroupMetadataFilter {
    /// The no-arg constructor: configure with the setters, then
    /// [`initialize`](Self::initialize).
    pub fn new() -> Self {
        Self::default()
    }

    /// `CaptureGroupMetadataFilter(Config)`: validates as Java does, the
    /// fields before the regex.
    pub fn from_config(config: CaptureGroupMetadataFilterConfig) -> Result<Self, TikaError> {
        if is_blank(config.source_field.as_deref()) {
            return Err(TikaError::config("Must specify a 'sourceField'"));
        }
        if is_blank(config.target_field.as_deref()) {
            return Err(TikaError::config("Must specify a 'targetField'"));
        }
        let regex = compile(config.regex.as_deref())?;
        Ok(CaptureGroupMetadataFilter {
            regex_string: config.regex,
            regex: Some(regex),
            source_field: config.source_field,
            target_field: config.target_field,
        })
    }

    pub fn set_regex(&mut self, regex: impl Into<String>) {
        self.regex_string = Some(regex.into());
    }

    pub fn set_source_field(&mut self, source_field: impl Into<String>) {
        self.source_field = Some(source_field.into());
    }

    pub fn set_target_field(&mut self, target_field: impl Into<String>) {
        self.target_field = Some(target_field.into());
    }

    pub fn get_regex(&self) -> Option<&str> {
        self.regex_string.as_deref()
    }

    pub fn get_source_field(&self) -> Option<&str> {
        self.source_field.as_deref()
    }

    pub fn get_target_field(&self) -> Option<&str> {
        self.target_field.as_deref()
    }

    /// `initialize()`: compiles the regex first, then checks the fields.
    pub fn initialize(&mut self) -> Result<(), TikaError> {
        self.regex = Some(compile(self.regex_string.as_deref())?);
        if is_blank(self.source_field.as_deref()) {
            return Err(TikaError::config("Must specify a 'sourceField'"));
        }
        if is_blank(self.target_field.as_deref()) {
            return Err(TikaError::config("Must specify a 'targetField'"));
        }
        Ok(())
    }
}

impl MetadataFilterBase for CaptureGroupMetadataFilter {
    /// Panics if not initialized, or if the regex has no group 1 (Java's
    /// `NullPointerException` and `IndexOutOfBoundsException`).
    fn filter_metadata(&self, metadata: &mut Metadata) {
        let source = self.source_field.as_deref().expect("sourceField is null");
        let Some(val) = metadata.get(source).map(str::to_string) else {
            return;
        };
        if is_blank(Some(&val)) {
            return;
        }
        let regex = self.regex.as_ref().expect("not initialized");
        if let Some(m) = regex.find(&val) {
            let target = self.target_field.as_deref().expect("targetField is null");
            // operator-configured, so it may legitimately be a reserved key
            metadata.set_trusted(target, m.group(1));
        }
    }
}

base_filter!(
    CaptureGroupMetadataFilter,
    "org.apache.tika.metadata.filter.CaptureGroupMetadataFilter"
);
