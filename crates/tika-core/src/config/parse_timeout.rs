// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config.ParseTimeout`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use crate::config::TimeoutLimits;
use crate::parser::ParseContext;

/// One task's clock: when it started, its total budget, and when it last
/// made progress (for a stall watchdog). Shared through the
/// `ParseContext` as `Arc<ParseTimeout>`, so a watchdog that holds it sees
/// every [`checkpoint`](Self::checkpoint).
#[derive(Debug)]
pub struct ParseTimeout {
    start: Instant,
    total_timeout_millis: i64,
    progress_timeout_millis: i64,
    /// Nanoseconds after `start` of the last checkpoint.
    last_progress_nanos: AtomicU64,
    warned_non_positive_request: AtomicBool,
    warned_sub_second_request: AtomicBool,
    warned_request_exceeds_total: AtomicBool,
}

fn nanos_since(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

impl ParseTimeout {
    /// `start(limits)`: a clock starting now. Panics on a negative timeout,
    /// or a zero progress timeout with a positive total (Java's
    /// `IllegalArgumentException`); warns on sub-second values.
    pub fn start(limits: &TimeoutLimits) -> ParseTimeout {
        let total = limits.get_total_task_timeout_millis();
        let progress = limits.get_progress_timeout_millis();
        if total < 0 {
            panic!("totalTaskTimeoutMillis must not be negative, was {total}");
        }
        if progress < 0 {
            panic!("progressTimeoutMillis must not be negative, was {progress}");
        }
        if progress == 0 && total > 0 {
            panic!(
                "progressTimeoutMillis of 0 with a positive totalTaskTimeoutMillis ({total}) \
                 would kill every task immediately; use a positive progress timeout"
            );
        }
        if total > 0 && total < 1000 {
            log::warn!(
                "totalTaskTimeoutMillis ({total}) is under one second -- this is often a \
                 seconds-vs-milliseconds mistake in the configuration"
            );
        }
        if progress > 0 && progress < 1000 {
            log::warn!(
                "progressTimeoutMillis ({progress}) is under one second -- this is often a \
                 seconds-vs-milliseconds mistake in the configuration"
            );
        }
        ParseTimeout {
            start: Instant::now(),
            total_timeout_millis: total,
            progress_timeout_millis: progress,
            last_progress_nanos: AtomicU64::new(0),
            warned_non_positive_request: AtomicBool::new(false),
            warned_sub_second_request: AtomicBool::new(false),
            warned_request_exceeds_total: AtomicBool::new(false),
        }
    }

    /// `getOrCreate(context)`: the context's clock, else a new one from the
    /// context's [`TimeoutLimits`], stored in the context.
    pub fn get_or_create(context: Option<&mut ParseContext>) -> Arc<ParseTimeout> {
        let Some(context) = context else {
            return Arc::new(ParseTimeout::start(&TimeoutLimits::default()));
        };
        if let Some(t) = context.get_arc::<ParseTimeout>() {
            return t;
        }
        let t = Arc::new(ParseTimeout::start(&TimeoutLimits::get(Some(context))));
        context.set_arc(Some(Arc::clone(&t)));
        t
    }

    /// `checkpoint(context)`: progress on the context's clock, if any.
    pub fn checkpoint_context(context: Option<&ParseContext>) {
        if let Some(t) = context.and_then(ParseContext::get::<ParseTimeout>) {
            t.checkpoint();
        }
    }

    /// `budgetFor(requested)`: what may be granted of a requested timeout:
    /// at most the time left (a non-positive request means all of it).
    pub fn budget_for(&self, requested_millis: i64) -> i64 {
        if requested_millis <= 0 {
            if !self
                .warned_non_positive_request
                .swap(true, Ordering::Relaxed)
            {
                log::warn!(
                    "non-positive timeout requested ({requested_millis}ms) -- treating as unset \
                     and using whatever remains of the task's total timeout instead"
                );
            }
            return self.remaining_millis();
        }
        if requested_millis < 1000 && !self.warned_sub_second_request.swap(true, Ordering::Relaxed)
        {
            log::warn!(
                "a requested timeout of {requested_millis}ms is under one second -- this is \
                 often a seconds-vs-milliseconds mistake in the caller's configuration"
            );
        }
        let total = self.total_timeout_millis;
        if total != i64::MAX
            && requested_millis > total
            && !self
                .warned_request_exceeds_total
                .swap(true, Ordering::Relaxed)
        {
            log::warn!(
                "a requested timeout of {requested_millis}ms exceeds totalTaskTimeoutMillis \
                 ({total}ms) -- it can never be granted in full; raise totalTaskTimeoutMillis \
                 or lower this timeout"
            );
        }
        requested_millis.min(self.remaining_millis())
    }

    pub fn get_total_timeout_millis(&self) -> i64 {
        self.total_timeout_millis
    }

    pub fn elapsed_millis(&self) -> i64 {
        (nanos_since(self.start) / 1_000_000) as i64
    }

    /// Time left of the total; `i64::MAX` when unbounded.
    pub fn remaining_millis(&self) -> i64 {
        if self.total_timeout_millis == i64::MAX {
            return i64::MAX;
        }
        (self.total_timeout_millis - self.elapsed_millis()).max(0)
    }

    /// Record progress now.
    pub fn checkpoint(&self) {
        self.last_progress_nanos
            .store(nanos_since(self.start), Ordering::Relaxed);
    }

    pub fn millis_since_last_progress(&self) -> i64 {
        let last = self.last_progress_nanos.load(Ordering::Relaxed);
        (nanos_since(self.start).saturating_sub(last) / 1_000_000) as i64
    }

    pub fn get_progress_timeout_millis(&self) -> i64 {
        self.progress_timeout_millis
    }
}
