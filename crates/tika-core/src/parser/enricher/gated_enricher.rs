// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.parser.enricher.GatedEnricher` and
//! `SizeGatedEnricher`.

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::metadata::Metadata;
use crate::mime::MediaType;
use crate::parser::enricher::{ImageCheck, ImageProbe, RecordedSizeCheck, ocr_warnings};
use crate::parser::{ParseContext, Parser};
use crate::sax::ContentHandler;

/// `GatedEnricher`: a text recognizer behind a chain of [`ImageCheck`]s,
/// in order. The first check to refuse keeps the image from the engine
/// and records `skipped:<reason>`; a check that fails (an error or a
/// panic) admits it.
pub struct GatedEnricher {
    parser: Arc<dyn Parser>,
    checks: Vec<Arc<dyn ImageCheck>>,
    decoration_name: String,
}

impl GatedEnricher {
    pub fn new(parser: Arc<dyn Parser>, checks: Vec<Arc<dyn ImageCheck>>) -> Self {
        let decoration_name = format!("Gated ({} checks)", checks.len());
        GatedEnricher {
            parser,
            checks,
            decoration_name,
        }
    }

    /// `getChecks()`.
    pub fn get_checks(&self) -> &[Arc<dyn ImageCheck>] {
        &self.checks
    }

    /// The first refusal's reason, `None` when every check admits.
    fn refusal(
        &self,
        tis: &mut TikaInputStream,
        metadata: &Metadata,
        context: &ParseContext,
    ) -> Option<String> {
        let mut probe = ImageProbe::new(tis, metadata);
        for check in &self.checks {
            let verdict = match catch_unwind(AssertUnwindSafe(|| {
                check.check(&mut probe, metadata, context)
            })) {
                Ok(Ok(verdict)) => verdict,
                Ok(Err(e)) => {
                    log::debug!("a check could not judge the image; admitting it: {e}");
                    continue;
                }
                Err(_) => {
                    log::debug!("a check could not judge the image (panic); admitting it");
                    continue;
                }
            };
            if !verdict.admitted() {
                // Java concatenates a null reason as "null"
                return Some(verdict.reason().unwrap_or("null").to_string());
            }
        }
        None
    }
}

impl Parser for GatedEnricher {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.parser.get_supported_types(context)
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if let Some(reason) = self.refusal(tis, metadata, context) {
            ocr_warnings::add_in_context(context, metadata, &format!("skipped:{reason}"));
            return Ok(());
        }
        self.parser.parse(tis, handler, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.enricher.GatedEnricher"
    }

    fn wrapped_parser(&self) -> Option<Arc<dyn Parser>> {
        Some(Arc::clone(&self.parser))
    }

    fn decoration_name(&self) -> Option<&str> {
        Some(&self.decoration_name)
    }
}

/// `SizeGatedEnricher` (deprecated in Java since 4.2, in favour of a
/// [`GatedEnricher`] with a [`RecordedSizeCheck`]): an image whose recorded
/// width or height falls short is not handed to the engine.
pub struct SizeGatedEnricher {
    parser: Arc<dyn Parser>,
    min_width: i32,
    min_height: i32,
    decoration_name: String,
}

impl SizeGatedEnricher {
    pub fn new(parser: Arc<dyn Parser>, min_width: i32, min_height: i32) -> Self {
        SizeGatedEnricher {
            parser,
            min_width,
            min_height,
            decoration_name: format!("Size-gated ({min_width}x{min_height})"),
        }
    }

    /// `tooSmall(metadata, minWidth, minHeight)`: as
    /// [`RecordedSizeCheck::too_small`].
    pub fn too_small(metadata: &Metadata, min_width: i32, min_height: i32) -> bool {
        RecordedSizeCheck::too_small(metadata, min_width, min_height)
    }

    pub fn get_min_width(&self) -> i32 {
        self.min_width
    }

    pub fn get_min_height(&self) -> i32 {
        self.min_height
    }
}

impl Parser for SizeGatedEnricher {
    fn get_supported_types(&self, context: &ParseContext) -> BTreeSet<MediaType> {
        self.parser.get_supported_types(context)
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if Self::too_small(metadata, self.min_width, self.min_height) {
            return Ok(());
        }
        self.parser.parse(tis, handler, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.enricher.SizeGatedEnricher"
    }

    fn wrapped_parser(&self) -> Option<Arc<dyn Parser>> {
        Some(Arc::clone(&self.parser))
    }

    fn decoration_name(&self) -> Option<&str> {
        Some(&self.decoration_name)
    }
}
