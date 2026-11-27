// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.extractor.EmbeddedDocumentUtil`.

use std::error::Error;
use std::sync::Arc;

use crate::detect::{Detector, NoOpDetector};
use crate::extractor::{EmbeddedDocumentExtractor, ParsingEmbeddedDocumentExtractor};
use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::mime::{MediaType, MimeType, MimeTypes};
use crate::parser::{ParseContext, Parser};
use crate::utils::exception_utils;

/// `getEmbeddedDocumentExtractor(context)`: the context's, else the
/// shared [`ParsingEmbeddedDocumentExtractor`].
pub fn get_embedded_document_extractor(
    context: &ParseContext,
) -> Arc<dyn EmbeddedDocumentExtractor> {
    context
        .get::<Arc<dyn EmbeddedDocumentExtractor>>()
        .cloned()
        .unwrap_or_else(ParsingEmbeddedDocumentExtractor::instance)
}

/// `getStatelessParser(context)`: the context's parser, or what it wraps
/// when it is stateful ([`Parser::is_stateful`]).
pub fn get_stateless_parser(context: &ParseContext) -> Option<Arc<dyn Parser>> {
    let p = context.get::<Arc<dyn Parser>>()?;
    if p.is_stateful() {
        return p.wrapped_parser();
    }
    Some(Arc::clone(p))
}

/// `getDetector(context)`: the context's, else a [`NoOpDetector`] (never a
/// default one: an unconfigured context gets no guess).
pub fn get_detector(context: &ParseContext) -> Arc<dyn Detector> {
    context
        .get::<Arc<dyn Detector>>()
        .cloned()
        .unwrap_or_else(NoOpDetector::instance)
}

/// `getMimeTypes(context)`: the context's, else the default types.
pub fn get_mime_types(context: &ParseContext) -> &MimeTypes {
    context
        .get::<MimeTypes>()
        .unwrap_or_else(|| MimeTypes::get_default_mime_types())
}

/// `getExtension(tis, metadata, context)`: the extension of the declared
/// `Content-Type` when it parses (`""` without a glob: a declared type is
/// not second-guessed); else of the detected type, which is written to
/// `Content-Type`; `.bin` when detection fails.
pub fn get_extension(
    tis: &mut TikaInputStream,
    metadata: &mut Metadata,
    context: &ParseContext,
) -> String {
    let mime_types = get_mime_types(context);
    if let Some(declared) = metadata.get(&http_headers::CONTENT_TYPE)
        && MediaType::parse(declared).is_some()
    {
        return extension_of(get_registered_mime_type(mime_types, declared));
    }
    let detected = get_detector(context)
        .detect(Some(tis), metadata, context)
        .and_then(|t| tis.reset().map(|()| t));
    match detected {
        Ok(t) => {
            let name = t.to_string();
            metadata.set(&http_headers::CONTENT_TYPE, name.as_str());
            extension_of(get_registered_mime_type(mime_types, &name))
        }
        Err(_) => ".bin".to_string(),
    }
}

fn extension_of(mime_type: Option<Arc<MimeType>>) -> String {
    mime_type
        .map(|m| m.get_extension().to_string())
        .unwrap_or_default()
}

fn get_registered_mime_type(mime_types: &MimeTypes, name: &str) -> Option<Arc<MimeType>> {
    mime_types.get_registered_mime_type(name).ok().flatten()
}

/// `normalizeMediaType(mediaType)` (deprecated): `image/ocr-x` →
/// `image/x`.
pub fn normalize_media_type(media_type: Option<&str>) -> Option<String> {
    media_type.map(|t| match t.strip_prefix("image/ocr-") {
        Some(rest) => format!("image/{rest}"),
        None => t.to_string(),
    })
}

/// `getExtensionForMediaType(mediaType)`: from the default types,
/// parameters ignored unless registered; `""` when unknown.
pub fn get_extension_for_media_type(media_type: Option<&str>) -> String {
    match media_type {
        None => String::new(),
        Some(t) => extension_of(get_registered_mime_type(
            MimeTypes::get_default_mime_types(),
            t,
        )),
    }
}

/// `EmbeddedResourcePrefix`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddedResourcePrefix {
    Embedded,
    Image,
    Thumbnail,
}

impl EmbeddedResourcePrefix {
    /// `getPrefix()`.
    pub fn get_prefix(self) -> &'static str {
        match self {
            EmbeddedResourcePrefix::Embedded => "embedded",
            EmbeddedResourcePrefix::Image => "image",
            EmbeddedResourcePrefix::Thumbnail => "thumbnail",
        }
    }
}

/// `generateResourceName(type, count, mediaType)`: `embedded-2.p7m`.
pub fn generate_resource_name(
    type_: EmbeddedResourcePrefix,
    count: i32,
    media_type: Option<&str>,
) -> String {
    format!(
        "{}-{count}{}",
        type_.get_prefix(),
        get_extension_for_media_type(media_type)
    )
}

/// `setGeneratedResourceName(metadata, type, count, mediaType)`: the name,
/// flagged as having an inferred extension.
pub fn set_generated_resource_name(
    metadata: &mut Metadata,
    type_: EmbeddedResourcePrefix,
    count: i32,
    media_type: Option<&str>,
) {
    metadata.set(
        &tika_core_properties::RESOURCE_NAME_KEY,
        generate_resource_name(type_, count, media_type).as_str(),
    );
    metadata.set_bool(
        &tika_core_properties::RESOURCE_NAME_EXTENSION_INFERRED,
        true,
    );
}

/// `recordException(t, metadata, context)`: formatted by the context's
/// exception-reporting policy (`None`: the deprecated two-argument form,
/// full detail).
pub fn record_exception(
    t: &(dyn Error + 'static),
    metadata: &mut Metadata,
    context: Option<&ParseContext>,
) {
    metadata.add(
        &tika_core_properties::TIKA_META_EXCEPTION_WARNING,
        exception_utils::format(t, context).as_str(),
    );
}

/// `recordEmbeddedStreamException(t, metadata, context)`.
pub fn record_embedded_stream_exception(
    t: &(dyn Error + 'static),
    metadata: &mut Metadata,
    context: Option<&ParseContext>,
) {
    metadata.add(
        &tika_core_properties::TIKA_META_EXCEPTION_EMBEDDED_STREAM,
        exception_utils::format(t, context).as_str(),
    );
}

/// `tryToFindExistingLeafParser(clazz, context)`: the parser of exactly
/// this class (by [`class_name`](Parser::class_name)) in the context's
/// parser, looking through decorators and composites.
pub fn try_to_find_existing_leaf_parser(
    class_name: &str,
    context: &ParseContext,
) -> Option<Arc<dyn Parser>> {
    let is = |p: &Arc<dyn Parser>| p.class_name() == class_name;
    let mut p = context.get::<Arc<dyn Parser>>().cloned()?;
    if is(&p) {
        return Some(p);
    }
    if p.wrapped_parser().is_some() {
        p = find_in_decorated(&p, class_name);
    }
    if is(&p) {
        return Some(p);
    }
    if p.component_parsers().is_some() {
        return find_in_composite(&p, class_name).filter(is);
    }
    None
}

/// `findInDecorated`: the class among the wrapped parsers, else the
/// innermost one.
fn find_in_decorated(p: &Arc<dyn Parser>, class_name: &str) -> Arc<dyn Parser> {
    let candidate = p.wrapped_parser().expect("a decorator");
    if candidate.class_name() == class_name {
        return candidate;
    }
    if candidate.wrapped_parser().is_some() {
        return find_in_decorated(&candidate, class_name);
    }
    candidate
}

/// `findInComposite`.
fn find_in_composite(p: &Arc<dyn Parser>, class_name: &str) -> Option<Arc<dyn Parser>> {
    for mut candidate in p.component_parsers().unwrap_or_default() {
        if candidate.class_name() == class_name {
            return Some(candidate);
        }
        if candidate.wrapped_parser().is_some() {
            candidate = find_in_decorated(&candidate, class_name);
        }
        if candidate.class_name() == class_name {
            return Some(candidate);
        }
        if candidate.component_parsers().is_some() {
            match find_in_composite(&candidate, class_name) {
                Some(c) if c.class_name() == class_name => return Some(c),
                _ => continue,
            }
        }
    }
    None
}
