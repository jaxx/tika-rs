// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.extractor.UnpackHandler` and `UnpackSelector`.

use std::io;

use crate::metadata::Metadata;
use crate::parser::ParseContext;

/// `UnpackHandler`: receives the bytes of each unpacked embedded document.
/// Lives in the `ParseContext` as `Arc<dyn UnpackHandler>`.
pub trait UnpackHandler: Send + Sync {
    /// `add(id, metadata, inputStream)`.
    fn add(&self, id: i32, metadata: &Metadata, input: &mut dyn io::Read) -> io::Result<()>;

    /// `getIds()`: the ids added so far.
    fn get_ids(&self) -> Vec<i32>;

    /// `close()` (`Closeable`).
    fn close(&self) -> io::Result<()>;
}

/// `UnpackSelector`: picks the embedded documents whose bytes are
/// unpacked. Lives in the `ParseContext` as `Arc<dyn UnpackSelector>`.
pub trait UnpackSelector: Send + Sync {
    /// `select(metadata)`.
    fn select(&self, metadata: &Metadata) -> bool;

    /// `select(metadata, context)`: the per-parse variant; by default the
    /// context is ignored.
    fn select_in(&self, metadata: &Metadata, _context: &ParseContext) -> bool {
        self.select(metadata)
    }
}

/// `UnpackSelector.AcceptAll`: selects everything.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AcceptAll;

/// `UnpackSelector.ACCEPT_ALL`.
pub const ACCEPT_ALL: AcceptAll = AcceptAll;

impl UnpackSelector for AcceptAll {
    fn select(&self, _metadata: &Metadata) -> bool {
        true
    }
}
