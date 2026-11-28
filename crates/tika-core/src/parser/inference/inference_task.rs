// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.InferenceTask`.

use super::{Engine, InferenceBinding, InferenceUnit};
use crate::error::TikaError;
use crate::parser::ParseContext;

/// `InferenceTask`: what a binding asks of its engine, named in the
/// binding's `"tasks"`: one call per unit for `embed`, all units in one
/// call for a document-level task. The task writes its output on each
/// unit's [destination](InferenceUnit::get_destination), never on the
/// target directly.
pub trait InferenceTask: Send + Sync {
    /// `validate(binding, engine)`: rejects an engine this task cannot
    /// use; called once at config load.
    fn validate(&self, _binding: &InferenceBinding, _engine: &dyn Engine) -> Result<(), TikaError> {
        Ok(())
    }

    /// `run(binding, units, engine, context)`. Java declares
    /// `IOException` and `TikaException`; both are `Err`.
    fn run(
        &self,
        binding: &InferenceBinding,
        units: &[InferenceUnit],
        engine: &dyn Engine,
        context: &mut ParseContext,
    ) -> Result<(), TikaError>;
}
