// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.language`: language detection
//! ([`detect`]) and translation ([`translate`]). tika-core has the
//! interfaces; the detectors and translators come from other modules.

pub mod detect;
pub mod translate;
