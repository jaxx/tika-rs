// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser` (as needed so far).

mod parse_context;

pub use parse_context::WriteLimiterFactory;

pub use parse_context::ParseContext;
