// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config.ExceptionReporting`.

use std::fmt;

use crate::parser::ParseContext;

/// How much of an exception goes into metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExceptionReportingLevel {
    /// Class names only.
    Redacted,
    /// The trace without messages.
    MessageRedacted,
    /// The whole trace.
    Full,
}

impl fmt::Display for ExceptionReportingLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ExceptionReportingLevel::Redacted => "REDACTED",
            ExceptionReportingLevel::MessageRedacted => "MESSAGE_REDACTED",
            ExceptionReportingLevel::Full => "FULL",
        })
    }
}

/// The policy for reporting exceptions (stack traces) in metadata: a
/// level and a maximum length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExceptionReporting {
    level: ExceptionReportingLevel,
    max_length: i32,
}

impl Default for ExceptionReporting {
    fn default() -> Self {
        ExceptionReporting {
            level: ExceptionReportingLevel::Full,
            max_length: Self::UNLIMITED,
        }
    }
}

impl ExceptionReporting {
    pub const UNLIMITED: i32 = -1;

    /// Panics on a bad `max_length`, as Java's setter throws.
    pub fn new(level: ExceptionReportingLevel, max_length: i32) -> Self {
        let mut r = ExceptionReporting::default();
        r.set_level(level);
        r.set_max_length(max_length);
        r
    }

    pub fn get_level(&self) -> ExceptionReportingLevel {
        self.level
    }
    pub fn set_level(&mut self, level: ExceptionReportingLevel) {
        self.level = level;
    }
    pub fn get_max_length(&self) -> i32 {
        self.max_length
    }

    /// Positive, or `-1` for unlimited; anything else panics (Java's
    /// `IllegalArgumentException`).
    pub fn set_max_length(&mut self, max_length: i32) {
        if max_length < Self::UNLIMITED || max_length == 0 {
            panic!("maxLength must be positive or -1 for unlimited, was {max_length}");
        }
        self.max_length = max_length;
    }

    /// `get(context)`: the context's policy, else the default (full,
    /// unlimited).
    pub fn get(context: Option<&ParseContext>) -> ExceptionReporting {
        context
            .and_then(ParseContext::get::<ExceptionReporting>)
            .copied()
            .unwrap_or_default()
    }
}

impl fmt::Display for ExceptionReporting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ExceptionReporting{{level={}, maxLength={}}}",
            self.level, self.max_length
        )
    }
}
