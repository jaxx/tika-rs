// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io`. Streams implement
//! [`crate::java::io::InputStream`] (Java's `InputStream` contract).
//!
//! Shared state: Java hands one object to several holders (a cache is read
//! by its stream, closed by the `TemporaryResources`, pinned by channels).
//! Here such objects are cheap handles over `Arc<Mutex<_>>`; what
//! `TemporaryResources` registers holds only a `Weak`, so nothing keeps
//! itself alive, and dropping the last holder releases what `close` would.

pub mod bounded_input_stream;
pub mod byte_array_source;
pub mod cache_memory_budget;
pub mod caching_input_stream;
pub mod caching_source;
pub mod channel;
pub mod endian_utils;
pub mod file_source;
pub mod filename_utils;
pub mod isolated_input;
pub mod lookahead_input_stream;
pub mod placeholder_source;
pub mod reopenable_source;
pub mod spooling_strategy;
pub mod stream_cache;
pub mod tail_stream;
pub mod temp_bytes_budget;
pub mod temporary_resources;
pub mod tika_input_source;
pub mod tika_input_stream;

pub use bounded_input_stream::BoundedInputStream;
pub use byte_array_source::ByteArraySource;
pub use cache_memory_budget::CacheMemoryBudget;
pub use caching_input_stream::CachingInputStream;
pub use caching_source::CachingSource;
pub use channel::{ContentView, SeekableByteChannel};
pub use file_source::FileSource;
pub use isolated_input::{IsolatedInput, Placement};
pub use lookahead_input_stream::LookaheadInputStream;
pub use placeholder_source::PlaceholderSource;
pub use reopenable_source::{Opener, ReopenableSource};
pub use spooling_strategy::SpoolingStrategy;
pub use stream_cache::StreamCache;
pub use tail_stream::TailStream;
pub use temp_bytes_budget::TempBytesBudget;
pub use temporary_resources::{ChargingOutputStream, Closer, TemporaryResources, close_all};
pub use tika_input_source::TikaInputSource;
pub use tika_input_stream::{StreamGauge, TaggedIoError, TikaInputStream};
