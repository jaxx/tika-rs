// SPDX-License-Identifier: Apache-2.0

//! Port of Tika's `tika-readability`: a Java port of Mozilla's
//! [Readability.js](https://github.com/mozilla/readability) (Copyright (c)
//! 2010 Arc90 Inc and Copyright (c) 2010-2026 Mozilla and Contributors,
//! Apache License 2.0), here over [`tika_jsoup`]'s document model.

mod article;
mod dom;
mod js_compat;
mod mini_json;
mod readability;
mod readability_options;
pub mod readerable;

pub use article::Article;
pub use readability::{Readability, ReadabilityLimitError};
pub use readability_options::ReadabilityOptions;
pub use readerable::{is_probably_readerable, is_probably_readerable_with};

/// `JsCompat.resolveUrl`: WHATWG `new URL(rel, base).href`, approximated;
/// `None` where the browser would throw.
pub fn resolve_url(base: Option<&str>, rel: &str) -> Option<String> {
    js_compat::resolve_url(base, rel)
}
