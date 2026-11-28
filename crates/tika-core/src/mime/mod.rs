// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime`.

mod clause;
pub mod hex_codec;
mod magic;
mod media_type;
mod mime_type;
mod mime_types;
mod mime_types_factory;
mod mime_types_reader;
mod patterns;
mod probabilistic_mime_detection_selector;
mod registry;

pub use clause::{Clause, MagicMatch};
pub use magic::Magic;
pub use media_type::{
    APPLICATION_XML, APPLICATION_ZIP, EMPTY, MediaType, OCTET_STREAM, TEXT_HTML, TEXT_PLAIN,
};
pub use mime_type::{MimeType, RootXml};
pub use mime_types::{MimeTypes, OCTET_STREAM_NAME, PLAIN_TEXT, RegistryRef, XML};
pub(crate) use mime_types::{MimeTypesHandle, read_magic_header};
pub use mime_types_factory::{MimeTypesFactory, TIKA_MIMETYPES_XML};
pub use mime_types_reader::{
    Attributes, DefaultHooks, MimeTypesReader, MimeTypesReaderHooks, ReaderState, keys,
};
pub use patterns::Patterns;
pub use probabilistic_mime_detection_selector::{
    Builder as ProbabilisticMimeDetectionSelectorBuilder, ProbabilisticMimeDetectionSelector,
};
pub use registry::MediaTypeRegistry;
