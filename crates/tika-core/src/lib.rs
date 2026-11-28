// SPDX-License-Identifier: Apache-2.0

//! Core of tika-rs, a port of `tika-core` (`org.apache.tika`).

pub mod config;
pub mod detect;
pub mod digest;
pub mod embedder;
pub mod error;
pub mod extractor;
pub mod io;
pub mod java;
pub mod language;
pub mod metadata;
pub mod mime;
pub mod parser;
pub mod quality;
pub mod renderer;
pub mod sax;
pub mod utils;
