// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config.TempLimits` (the value type; the
//! `ParseContext` helpers `get`, `seedBudget`, `apply`, `isReached` and
//! `throwIfReached` arrive with `ParseContext`).

use std::fmt;
use std::sync::Arc;

use crate::io::TempBytesBudget;

/// The per-task temp-file byte limit (`-1`: unlimited).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TempLimits {
    max_temp_bytes: i64,
}

impl TempLimits {
    pub const UNLIMITED: i64 = -1;
    pub const DEFAULT_MAX_TEMP_BYTES: i64 = 50 * 1024 * 1024 * 1024;

    /// Panics (Java `IllegalArgumentException`) unless positive or `-1`.
    pub fn new(max_temp_bytes: i64) -> Self {
        let mut l = TempLimits::default();
        l.set_max_temp_bytes(max_temp_bytes);
        l
    }

    pub fn max_temp_bytes(&self) -> i64 {
        self.max_temp_bytes
    }

    pub fn set_max_temp_bytes(&mut self, max_temp_bytes: i64) {
        if max_temp_bytes == 0 || max_temp_bytes < Self::UNLIMITED {
            panic!("maxTempBytes must be positive, or -1 for no limit: {max_temp_bytes}");
        }
        self.max_temp_bytes = max_temp_bytes;
    }

    /// A fresh budget for one task; `None` when unlimited.
    pub fn new_budget(&self) -> Option<Arc<TempBytesBudget>> {
        (self.max_temp_bytes >= 0).then(|| Arc::new(TempBytesBudget::new(self.max_temp_bytes)))
    }

    /// This limit, no looser than `ceiling` (Java returns `this` or a new
    /// instance; a copy here).
    pub fn tightened_to(&self, ceiling: &TempLimits) -> TempLimits {
        if ceiling.max_temp_bytes < 0
            || (self.max_temp_bytes >= 0 && self.max_temp_bytes <= ceiling.max_temp_bytes)
        {
            return *self;
        }
        TempLimits::new(ceiling.max_temp_bytes)
    }
}

impl Default for TempLimits {
    fn default() -> Self {
        TempLimits {
            max_temp_bytes: Self::DEFAULT_MAX_TEMP_BYTES,
        }
    }
}

impl fmt::Display for TempLimits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TempLimits{{maxTempBytes={}}}", self.max_temp_bytes)
    }
}
