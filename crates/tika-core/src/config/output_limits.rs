// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config.OutputLimits`.

use crate::parser::ParseContext;

/// Output and XML-security limits for one parse (write limit, XML depth,
/// zip-bomb thresholds), carried in the `ParseContext`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutputLimits {
    write_limit: i32,
    throw_on_write_limit: bool,
    max_xml_depth: i32,
    max_package_entry_depth: i32,
    zip_bomb_threshold: i64,
    zip_bomb_ratio: i64,
}

impl Default for OutputLimits {
    fn default() -> Self {
        OutputLimits {
            write_limit: Self::UNLIMITED,
            throw_on_write_limit: false,
            max_xml_depth: 100,
            max_package_entry_depth: 20,
            zip_bomb_threshold: 1_000_000,
            zip_bomb_ratio: 1000,
        }
    }
}

/// `EmbeddedLimits.tighter`: a negative value is unlimited.
fn tighter(requested: i32, ceiling: i32) -> i32 {
    if ceiling < 0 {
        requested
    } else if requested < 0 {
        ceiling
    } else {
        requested.min(ceiling)
    }
}

impl OutputLimits {
    pub const UNLIMITED: i32 = -1;

    pub fn new(
        write_limit: i32,
        throw_on_write_limit: bool,
        max_xml_depth: i32,
        zip_bomb_threshold: i64,
        zip_bomb_ratio: i64,
    ) -> Self {
        OutputLimits {
            write_limit,
            throw_on_write_limit,
            max_xml_depth,
            zip_bomb_threshold,
            zip_bomb_ratio,
            ..Default::default()
        }
    }

    pub fn get_write_limit(&self) -> i32 {
        self.write_limit
    }
    pub fn set_write_limit(&mut self, write_limit: i32) {
        self.write_limit = write_limit;
    }
    pub fn is_throw_on_write_limit(&self) -> bool {
        self.throw_on_write_limit
    }
    pub fn set_throw_on_write_limit(&mut self, throw: bool) {
        self.throw_on_write_limit = throw;
    }
    pub fn get_max_xml_depth(&self) -> i32 {
        self.max_xml_depth
    }
    pub fn set_max_xml_depth(&mut self, max_xml_depth: i32) {
        self.max_xml_depth = max_xml_depth;
    }
    /// Deprecated in Java (4.2): use the embedded limits' max depth.
    pub fn get_max_package_entry_depth(&self) -> i32 {
        self.max_package_entry_depth
    }
    /// Deprecated in Java (4.2); logs a warning, as Java does.
    pub fn set_max_package_entry_depth(&mut self, depth: i32) {
        log::warn!(
            "maxPackageEntryDepth is deprecated and will be removed in 4.3; use embedded-limits maxDepth"
        );
        self.max_package_entry_depth = depth;
    }
    pub fn get_zip_bomb_threshold(&self) -> i64 {
        self.zip_bomb_threshold
    }
    pub fn set_zip_bomb_threshold(&mut self, threshold: i64) {
        self.zip_bomb_threshold = threshold;
    }
    pub fn get_zip_bomb_ratio(&self) -> i64 {
        self.zip_bomb_ratio
    }
    pub fn set_zip_bomb_ratio(&mut self, ratio: i64) {
        self.zip_bomb_ratio = ratio;
    }

    /// These limits, no looser than `ceiling` (`throwOnWriteLimit` is the
    /// request's own choice). Java returns `this` when nothing changes; a
    /// copy here.
    pub fn tightened_to(&self, ceiling: &OutputLimits) -> OutputLimits {
        OutputLimits {
            write_limit: tighter(self.write_limit, ceiling.write_limit),
            throw_on_write_limit: self.throw_on_write_limit,
            max_xml_depth: self.max_xml_depth.min(ceiling.max_xml_depth),
            max_package_entry_depth: self
                .max_package_entry_depth
                .min(ceiling.max_package_entry_depth),
            zip_bomb_threshold: self.zip_bomb_threshold.min(ceiling.zip_bomb_threshold),
            zip_bomb_ratio: self.zip_bomb_ratio.min(ceiling.zip_bomb_ratio),
        }
    }

    /// `get(context)`: the context's limits, else the defaults.
    pub fn get(context: Option<&ParseContext>) -> OutputLimits {
        context
            .and_then(ParseContext::get::<OutputLimits>)
            .copied()
            .unwrap_or_default()
    }
}

impl std::fmt::Display for OutputLimits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "OutputLimits{{writeLimit={}, throwOnWriteLimit={}, maxXmlDepth={}, \
             maxPackageEntryDepth={}, zipBombThreshold={}, zipBombRatio={}}}",
            self.write_limit,
            self.throw_on_write_limit,
            self.max_xml_depth,
            self.max_package_entry_depth,
            self.zip_bomb_threshold,
            self.zip_bomb_ratio
        )
    }
}
