// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Rendering`.

use super::Property;

pub const RENDERING_PREFIX: &str = "tk:rendering:";

properties! {
    RENDERED_BY = Property::reserved_external_text_bag("tk:rendering:rendered-by");
    RENDERED_MS = Property::reserved_external_real("tk:rendering:rendering-time-ms");
    /// 1-based pages of this document the engine could not render: refused for
    /// their size, failed, or timed out. On the document, beside the warning
    /// that says why; a page skipped by policy (below the minimum size) is not
    /// listed. A metafile is page 1.
    RENDER_FAILED_PAGE = Property::reserved_internal_integer_sequence("tk:rendering:failed-page");
    /// Time PDFBox took to render the page to a `BufferedImage`.
    PDFBOX_RENDERING_TIME_MS = Property::reserved_external_real("tk:rendering:pdfbox-rendering-ms");
    /// Time PDFBox/java took to write the rendered image out (encoding cost
    /// varies by format).
    PDFBOX_IMAGE_WRITING_TIME_MS = Property::reserved_external_real("tk:rendering:pdfbox-image-writing-ms");
}
