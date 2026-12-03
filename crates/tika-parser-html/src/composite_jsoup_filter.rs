// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.CompositeJsoupFilter`.

use std::sync::Arc;

use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;

use crate::JsoupFilter;
use crate::dom::Document;

/// `CompositeJsoupFilter` (`jsoup-filters`): runs its filters in order,
/// each on the previous one's result.
#[derive(Debug, Clone)]
pub struct CompositeJsoupFilter {
    filters: Vec<Arc<dyn JsoupFilter>>,
}

impl CompositeJsoupFilter {
    pub fn new(filters: Vec<Arc<dyn JsoupFilter>>) -> Self {
        CompositeJsoupFilter { filters }
    }

    /// `getFilters()`.
    pub fn get_filters(&self) -> &[Arc<dyn JsoupFilter>] {
        &self.filters
    }
}

impl JsoupFilter for CompositeJsoupFilter {
    fn filter(
        &self,
        mut document: Document,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> Document {
        for f in &self.filters {
            document = f.filter(document, metadata, context);
        }
        document
    }
}
