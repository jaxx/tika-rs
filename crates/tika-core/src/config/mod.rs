// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.config` (as needed so far).

mod json_config;
mod temp_limits;

pub use json_config::JsonConfig;
pub use temp_limits::TempLimits;
