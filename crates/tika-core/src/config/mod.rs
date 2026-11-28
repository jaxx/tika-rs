// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config` (as needed so far).

mod embedded_limits;
mod exception_reporting;
mod json_config;
mod output_limits;
pub mod parse_context_config;
mod parse_timeout;
mod temp_limits;
mod timeout_limits;

pub use embedded_limits::EmbeddedLimits;
pub use exception_reporting::{ExceptionReporting, ExceptionReportingLevel};
pub use json_config::JsonConfig;
pub use output_limits::OutputLimits;
pub use parse_timeout::ParseTimeout;
pub use temp_limits::TempLimits;
pub use timeout_limits::TimeoutLimits;
