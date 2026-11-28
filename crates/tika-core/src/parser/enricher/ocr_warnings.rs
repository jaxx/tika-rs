// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.enricher.OcrWarnings`.

use crate::extractor::ParentMetadata;
use crate::metadata::Metadata;
use crate::metadata::tika_core_properties::{self, EmbeddedResourceType};
use crate::parser::ParseContext;

/// `add(metadata, code)`: adds `code` to `tk:ocr-warnings` unless it is
/// there.
pub fn add(metadata: &mut Metadata, code: &str) {
    let warnings = &*tika_core_properties::OCR_WARNINGS;
    if metadata.get_values(warnings).iter().any(|w| w == code) {
        return;
    }
    metadata.add(warnings, code);
}

/// `add(context, metadata, code)`: [`add`], and
/// [`add_to_inline_parent`].
pub fn add_in_context(context: &ParseContext, metadata: &mut Metadata, code: &str) {
    add(metadata, code);
    add_to_inline_parent(context, metadata, code);
}

/// `addToInlineParent(context, metadata, code)`: an inline image's warning
/// is also its parent's. The parent's write is queued on its
/// [`ParentMetadata`], for the parent's owner to apply.
pub fn add_to_inline_parent(context: &ParseContext, metadata: &Metadata, code: &str) {
    let Some(parent) = context.get::<ParentMetadata>() else {
        return;
    };
    if metadata.get(&*tika_core_properties::EMBEDDED_RESOURCE_TYPE)
        != Some(EmbeddedResourceType::Inline.to_string().as_str())
    {
        return;
    }
    let code = code.to_string();
    parent.queue_write(move |m| add(m, &code));
}
