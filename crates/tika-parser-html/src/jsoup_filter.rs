// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.JsoupFilter`.

use std::fmt;

use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;

use crate::dom::Document;

/// `JsoupFilter`: rewrites the parsed document before
/// [`JSoupParser`](crate::JSoupParser) emits it (main content extraction,
/// cleanup). Put an `Arc<dyn JsoupFilter>` in the [`ParseContext`]; it runs
/// for documents, not for inline HTML (`parse_inline`, `parse_string`).
pub trait JsoupFilter: fmt::Debug + Send + Sync {
    /// `filter(document, metadata, context)`: the document to emit,
    /// `document` changed or a replacement.
    fn filter(
        &self,
        document: Document,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> Document;
}
