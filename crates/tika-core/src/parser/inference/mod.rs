// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference` (so far `InputKind` and
//! `Engine`).

mod engine;
mod input_kind;

pub use engine::Engine;
pub use input_kind::InputKind;
