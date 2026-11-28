// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.Engine`.

use std::io;

/// `Engine`: a model or service an inference binding calls (one endpoint
/// or one local binary with its settings). It lives as long as the config
/// that loaded it.
pub trait Engine: Send + Sync {
    /// `close()`: releases what the engine holds; nothing by default.
    fn close(&self) -> io::Result<()> {
        Ok(())
    }
}
