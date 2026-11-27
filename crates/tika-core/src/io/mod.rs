// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io`. Streams implement
//! [`crate::java::io::InputStream`] (Java's `InputStream` contract).

pub mod bounded_input_stream;
pub mod endian_utils;
pub mod filename_utils;
pub mod lookahead_input_stream;
pub mod tail_stream;

pub use bounded_input_stream::BoundedInputStream;
pub use lookahead_input_stream::LookaheadInputStream;
pub use tail_stream::TailStream;
