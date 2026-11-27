// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config.TimeoutLimits`.

use std::fmt;

use crate::error::TikaError;
use crate::parser::ParseContext;

/// A task's time limits: the total, and the longest stretch without
/// progress. `i64::MAX` is unbounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimeoutLimits {
    total_task_timeout_millis: i64,
    progress_timeout_millis: i64,
    throw_on_deadline: bool,
}

impl Default for TimeoutLimits {
    fn default() -> Self {
        TimeoutLimits {
            total_task_timeout_millis: Self::DEFAULT_TOTAL_TASK_TIMEOUT_MILLIS,
            progress_timeout_millis: Self::DEFAULT_PROGRESS_TIMEOUT_MILLIS,
            throw_on_deadline: false,
        }
    }
}

/// Java's `IllegalArgumentException` for a negative timeout.
fn check_non_negative(millis: i64, name: &str) -> i64 {
    if millis < 0 {
        panic!("{name} must be >= 0, was {millis}; use Long.MAX_VALUE for unbounded");
    }
    millis
}

impl TimeoutLimits {
    pub const DEFAULT_TOTAL_TASK_TIMEOUT_MILLIS: i64 = 3_600_000;
    pub const DEFAULT_PROGRESS_TIMEOUT_MILLIS: i64 = 120_000;

    /// Panics on a negative value (Java's `IllegalArgumentException`).
    pub fn new(total_task_timeout_millis: i64, progress_timeout_millis: i64) -> Self {
        let mut t = TimeoutLimits::default();
        t.set_total_task_timeout_millis(total_task_timeout_millis);
        t.set_progress_timeout_millis(progress_timeout_millis);
        t
    }

    pub fn get_total_task_timeout_millis(&self) -> i64 {
        self.total_task_timeout_millis
    }
    pub fn set_total_task_timeout_millis(&mut self, millis: i64) {
        self.total_task_timeout_millis = check_non_negative(millis, "totalTaskTimeoutMillis");
    }
    pub fn get_progress_timeout_millis(&self) -> i64 {
        self.progress_timeout_millis
    }
    pub fn set_progress_timeout_millis(&mut self, millis: i64) {
        self.progress_timeout_millis = check_non_negative(millis, "progressTimeoutMillis");
    }
    pub fn is_throw_on_deadline(&self) -> bool {
        self.throw_on_deadline
    }
    pub fn set_throw_on_deadline(&mut self, v: bool) {
        self.throw_on_deadline = v;
    }

    /// `Initializable.initialize()`: rejects a zero progress timeout with a
    /// positive total; warns when the progress timeout exceeds the total.
    pub fn initialize(&self) -> Result<(), TikaError> {
        if self.progress_timeout_millis == 0 && self.total_task_timeout_millis > 0 {
            return Err(TikaError::config(format!(
                "progressTimeoutMillis of 0 with a positive totalTaskTimeoutMillis ({}) would \
                 kill every task immediately; use a positive progress timeout",
                self.total_task_timeout_millis
            )));
        }
        if self.total_task_timeout_millis > 0
            && self.progress_timeout_millis > self.total_task_timeout_millis
        {
            log::warn!(
                "progressTimeoutMillis ({}) > totalTaskTimeoutMillis ({}) -- the stall detector \
                 can never fire; set them equal to disable it deliberately",
                self.progress_timeout_millis,
                self.total_task_timeout_millis
            );
        }
        Ok(())
    }

    /// Both timeouts at most `max_millis` (Java returns `this` when already
    /// within; a copy here).
    pub fn clamped_to(&self, max_millis: i64) -> TimeoutLimits {
        TimeoutLimits {
            total_task_timeout_millis: self.total_task_timeout_millis.min(max_millis),
            progress_timeout_millis: self.progress_timeout_millis.min(max_millis),
            throw_on_deadline: self.throw_on_deadline,
        }
    }

    /// `get(context)`: the context's limits, else the defaults.
    pub fn get(context: Option<&ParseContext>) -> TimeoutLimits {
        context
            .and_then(ParseContext::get::<TimeoutLimits>)
            .copied()
            .unwrap_or_default()
    }
}

impl fmt::Display for TimeoutLimits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TimeoutLimits{{totalTaskTimeoutMillis={}, progressTimeoutMillis={}, throwOnDeadline={}}}",
            self.total_task_timeout_millis, self.progress_timeout_millis, self.throw_on_deadline
        )
    }
}
