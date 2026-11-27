// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config.EmbeddedLimits`.

use std::fmt;

use crate::parser::ParseContext;

/// Limits on embedded documents: nesting depth and total count, each
/// either throwing or just stopping (and recording) when reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EmbeddedLimits {
    max_depth: i32,
    throw_on_max_depth: bool,
    max_count: i32,
    throw_on_max_count: bool,
}

impl Default for EmbeddedLimits {
    fn default() -> Self {
        EmbeddedLimits {
            max_depth: Self::DEFAULT_MAX_DEPTH,
            throw_on_max_depth: false,
            max_count: Self::UNLIMITED,
            throw_on_max_count: false,
        }
    }
}

/// `tighter`: a negative value is unlimited.
pub(crate) fn tighter(requested: i32, ceiling: i32) -> i32 {
    if ceiling < 0 {
        requested
    } else if requested < 0 {
        ceiling
    } else {
        requested.min(ceiling)
    }
}

impl EmbeddedLimits {
    pub const UNLIMITED: i32 = -1;
    pub const DEFAULT_MAX_DEPTH: i32 = 20;

    pub fn new(
        max_depth: i32,
        throw_on_max_depth: bool,
        max_count: i32,
        throw_on_max_count: bool,
    ) -> Self {
        EmbeddedLimits {
            max_depth,
            throw_on_max_depth,
            max_count,
            throw_on_max_count,
        }
    }

    pub fn get_max_depth(&self) -> i32 {
        self.max_depth
    }
    pub fn set_max_depth(&mut self, max_depth: i32) {
        self.max_depth = max_depth;
    }
    pub fn is_throw_on_max_depth(&self) -> bool {
        self.throw_on_max_depth
    }
    pub fn set_throw_on_max_depth(&mut self, v: bool) {
        self.throw_on_max_depth = v;
    }
    pub fn get_max_count(&self) -> i32 {
        self.max_count
    }
    pub fn set_max_count(&mut self, max_count: i32) {
        self.max_count = max_count;
    }
    pub fn is_throw_on_max_count(&self) -> bool {
        self.throw_on_max_count
    }
    pub fn set_throw_on_max_count(&mut self, v: bool) {
        self.throw_on_max_count = v;
    }

    /// `get(context)`: the context's limits, else the defaults.
    pub fn get(context: Option<&ParseContext>) -> EmbeddedLimits {
        context
            .and_then(ParseContext::get::<EmbeddedLimits>)
            .copied()
            .unwrap_or_default()
    }

    /// These limits, no looser than `ceiling` (the throw flags are the
    /// request's own). Java returns `this` when nothing changes; a copy
    /// here.
    pub fn tightened_to(&self, ceiling: &EmbeddedLimits) -> EmbeddedLimits {
        EmbeddedLimits {
            max_depth: tighter(self.max_depth, ceiling.max_depth),
            max_count: tighter(self.max_count, ceiling.max_count),
            ..*self
        }
    }
}

impl fmt::Display for EmbeddedLimits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "EmbeddedLimits{{maxDepth={}, throwOnMaxDepth={}, maxCount={}, throwOnMaxCount={}}}",
            self.max_depth, self.throw_on_max_depth, self.max_count, self.throw_on_max_count
        )
    }
}
