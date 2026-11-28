// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.InferenceSelection`.

/// `InferenceSelection`: the per-request choice among the configured
/// bindings, under `"inference"` in `parse-context`. Not enabled runs
/// none; `bindings` names the ones that run, every enabled binding when
/// empty. A name not configured fails the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InferenceSelection {
    enabled: bool,
    bindings: Vec<String>,
}

impl Default for InferenceSelection {
    fn default() -> Self {
        InferenceSelection {
            enabled: true,
            bindings: Vec::new(),
        }
    }
}

impl InferenceSelection {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn get_bindings(&self) -> &[String] {
        &self.bindings
    }

    /// `setBindings(bindings)`: `None` is empty.
    pub fn set_bindings(&mut self, bindings: Option<Vec<String>>) {
        self.bindings = bindings.unwrap_or_default();
    }
}
