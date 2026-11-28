// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Jupyter`.
//!
//! Properties of a Jupyter notebook, read from its top-level metadata.

use super::Property;

pub const JUPYTER_PREFIX: &str = "jupyter:";

properties! {
    /// The kernel the notebook was saved with, `metadata.kernelspec.name`,
    /// e.g. &quot;python3&quot;.
    KERNEL = Property::external_text("jupyter:kernel");
    /// The programming language of the notebook,
    /// `metadata.language_info.name`, else `metadata.kernelspec.language`.
    LANGUAGE = Property::external_text("jupyter:language");
    /// The notebook format version as major.minor, e.g. &quot;4.5&quot;.
    NBFORMAT = Property::external_text("jupyter:nbformat");
}
