// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config.TempLimits`.

use std::fmt;
use std::sync::Arc;

use crate::error::{Result, TikaError};
use crate::io::{TempBytesBudget, TemporaryResources, TikaInputStream};
use crate::parser::ParseContext;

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

    /// `get(context)`: the context's limits, else the default.
    pub fn get(context: Option<&ParseContext>) -> TempLimits {
        context
            .and_then(ParseContext::get::<TempLimits>)
            .copied()
            .unwrap_or_default()
    }

    /// `seedBudget(context)`: give the task a budget from its limits, unless
    /// it already has one.
    pub fn seed_budget(context: Option<&mut ParseContext>) {
        let Some(context) = context else {
            return;
        };
        let Some(limits) = context.get::<TempLimits>().copied() else {
            return;
        };
        if context.get::<TempBytesBudget>().is_some() {
            return;
        }
        if let Some(budget) = limits.new_budget() {
            context.set_arc(Some(budget));
        }
    }

    /// `apply(tis, context)`: charge `tis`'s temp files to the task's budget;
    /// `Err(TempLimitReached)` if the task is already over it (Java throws
    /// the unchecked `TempLimitReachedException`).
    pub fn apply(tis: Option<&TikaInputStream>, context: Option<&ParseContext>) -> Result<()> {
        if let (Some(tis), Some(context)) = (tis, context) {
            tis.set_temp_budget(context.get_arc::<TempBytesBudget>());
        }
        Self::throw_if_reached(context)
    }

    /// `apply(tmp, context)`.
    pub fn apply_to_resources(tmp: Option<&TemporaryResources>, context: Option<&ParseContext>) {
        if let (Some(tmp), Some(context)) = (tmp, context) {
            tmp.set_temp_budget(context.get_arc::<TempBytesBudget>());
        }
    }

    /// `isReached(context)`.
    pub fn is_reached(context: Option<&ParseContext>) -> bool {
        context
            .and_then(ParseContext::get::<TempBytesBudget>)
            .is_some_and(TempBytesBudget::is_limit_reached)
    }

    /// `throwIfReached(context)`.
    pub fn throw_if_reached(context: Option<&ParseContext>) -> Result<()> {
        match context.and_then(ParseContext::get::<TempBytesBudget>) {
            Some(b) if b.is_limit_reached() => Err(TikaError::temp_limit_reached(b.max_bytes())),
            _ => Ok(()),
        }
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
