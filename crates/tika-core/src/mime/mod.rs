// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime`.

mod media_type;
mod registry;

pub use media_type::{
    APPLICATION_XML, APPLICATION_ZIP, EMPTY, MediaType, OCTET_STREAM, TEXT_HTML, TEXT_PLAIN,
};
pub use registry::MediaTypeRegistry;
