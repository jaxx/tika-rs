// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.NoOpDetector`.

use std::io;
use std::sync::{Arc, LazyLock};

use crate::detect::Detector;
use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::metadata::Metadata;
use crate::mime::{MediaType, OCTET_STREAM};
use crate::parser::ParseContext;

/// Always `application/octet-stream`, reading nothing.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoOpDetector;

static INSTANCE: LazyLock<Arc<dyn Detector>> = LazyLock::new(|| Arc::new(NoOpDetector));

impl NoOpDetector {
    /// `INSTANCE`, shared.
    pub fn instance() -> Arc<dyn Detector> {
        Arc::clone(&INSTANCE)
    }
}

impl Detector for NoOpDetector {
    /// Marks and resets the stream (the detector contract) without
    /// reading it.
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        if let Some(tis) = tis {
            tis.mark(1);
            tis.reset()?;
        }
        Ok(OCTET_STREAM.clone())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.NoOpDetector"
    }
}
