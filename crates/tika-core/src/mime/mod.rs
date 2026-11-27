// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime`.

mod clause;
mod magic;
mod media_type;
mod mime_type;
mod patterns;
mod registry;

pub use clause::{Clause, MagicMatch};
pub use magic::Magic;
pub use media_type::{
    APPLICATION_XML, APPLICATION_ZIP, EMPTY, MediaType, OCTET_STREAM, TEXT_HTML, TEXT_PLAIN,
};
pub use mime_type::{MimeType, RootXml};
pub use patterns::Patterns;
pub use registry::MediaTypeRegistry;
