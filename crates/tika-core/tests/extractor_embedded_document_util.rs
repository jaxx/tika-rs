// SPDX-License-Identifier: Apache-2.0

//! Ports of `EmbeddedDocumentUtilTest` (the trace has no `\tat` frames in
//! Rust, so the frame assertions are dropped) and
//! `EmbeddedDocumentUtilExtensionTest`.

use std::io;

use tika_core::config::{ExceptionReporting, ExceptionReportingLevel as Level};
use tika_core::error::TikaError;
use tika_core::extractor::embedded_document_util::{
    EmbeddedResourcePrefix, generate_resource_name, get_extension, get_extension_for_media_type,
    normalize_media_type, record_embedded_stream_exception, record_exception,
    set_generated_resource_name,
};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, Property, http_headers, tika_core_properties};
use tika_core::mime::{MediaType, MimeTypes};
use tika_core::parser::ParseContext;

const MESSAGE: &str = "inner secret";

fn wrapped() -> TikaError {
    TikaError::tika("Unexpected RuntimeException from a parser")
        .with_source(io::Error::other(MESSAGE))
}

fn context(level: Level) -> ParseContext {
    let mut context = ParseContext::new();
    context.set(Some(ExceptionReporting::new(
        level,
        ExceptionReporting::UNLIMITED,
    )));
    context
}

const LEVELS: [Level; 3] = [Level::Redacted, Level::MessageRedacted, Level::Full];

fn assert_level(level: Level, metadata: &Metadata, key: &Property) {
    let recorded = metadata.get(key).unwrap();
    assert!(
        recorded.starts_with("org.apache.tika.exception.TikaException"),
        "{recorded}"
    );
    assert!(recorded.contains("java.io.IOException"), "{recorded}");
    assert_eq!(
        level == Level::Full,
        recorded.contains(MESSAGE),
        "{level:?}:\n{recorded}"
    );
}

// Java: EmbeddedDocumentUtilTest#recordExceptionHonorsPolicy
#[test]
fn record_exception_honors_policy() {
    for level in LEVELS {
        let mut metadata = Metadata::new();
        record_exception(&wrapped(), &mut metadata, Some(&context(level)));
        assert_level(
            level,
            &metadata,
            &tika_core_properties::TIKA_META_EXCEPTION_WARNING,
        );
    }
}

// Java: EmbeddedDocumentUtilTest#recordEmbeddedStreamExceptionHonorsPolicy
#[test]
fn record_embedded_stream_exception_honors_policy() {
    for level in LEVELS {
        let mut metadata = Metadata::new();
        record_embedded_stream_exception(&wrapped(), &mut metadata, Some(&context(level)));
        assert_level(
            level,
            &metadata,
            &tika_core_properties::TIKA_META_EXCEPTION_EMBEDDED_STREAM,
        );
    }
}

// Java: EmbeddedDocumentUtilTest#deprecatedFormsAreFullAndKeepTheWrapper
#[test]
fn deprecated_forms_are_full_and_keep_the_wrapper() {
    let mut metadata = Metadata::new();
    record_exception(&wrapped(), &mut metadata, None);
    record_embedded_stream_exception(&wrapped(), &mut metadata, None);
    assert_level(
        Level::Full,
        &metadata,
        &tika_core_properties::TIKA_META_EXCEPTION_WARNING,
    );
    assert_level(
        Level::Full,
        &metadata,
        &tika_core_properties::TIKA_META_EXCEPTION_EMBEDDED_STREAM,
    );
}

// Java: EmbeddedDocumentUtilTest#maxLengthBoundsBothKeys
#[test]
fn max_length_bounds_both_keys() {
    let mut context = ParseContext::new();
    context.set(Some(ExceptionReporting::new(Level::Full, 40)));
    let mut metadata = Metadata::new();
    record_exception(&wrapped(), &mut metadata, Some(&context));
    record_embedded_stream_exception(&wrapped(), &mut metadata, Some(&context));
    for key in [
        &*tika_core_properties::TIKA_META_EXCEPTION_WARNING,
        &*tika_core_properties::TIKA_META_EXCEPTION_EMBEDDED_STREAM,
    ] {
        let recorded = metadata.get(key).unwrap();
        assert!(recorded.ends_with("...[truncated]"), "{recorded}");
        assert!(!recorded.contains(MESSAGE), "{recorded}");
    }
}

fn ext(t: &str) -> String {
    get_extension_for_media_type(Some(t))
}

// Java: EmbeddedDocumentUtilExtensionTest#testParametersDoNotSuppressExtension
#[test]
fn test_parameters_do_not_suppress_extension() {
    assert_eq!(
        ".p7m",
        ext("application/pkcs7-mime; smime-type=signed-data")
    );
    assert_eq!(".txt", ext("text/plain; charset=UTF-8"));
    assert_eq!(".js", ext("text/javascript; charset=UTF-8"));
    assert_eq!(".css", ext("text/css; charset=ISO-2022-JP"));
    assert_eq!(".html", ext("text/html; charset=windows-1252"));
}

// Java: EmbeddedDocumentUtilExtensionTest#testUnparameterizedStillWorks
#[test]
fn test_unparameterized_still_works() {
    assert_eq!(".p7s", ext("application/pkcs7-signature"));
    assert_eq!(".png", ext("image/png"));
    assert_eq!(".txt", ext("text/plain"));
}

// Java: EmbeddedDocumentUtilExtensionTest#testRegisteredParameterizedTypeWinsOverBaseType
#[test]
fn test_registered_parameterized_type_wins_over_base_type() {
    assert_eq!(".ditamap", ext("application/dita+xml;format=map"));
    assert_eq!(".dita", ext("application/dita+xml;format=topic"));
}

// Java: EmbeddedDocumentUtilExtensionTest#testUnknownAndNull
#[test]
fn test_unknown_and_null() {
    assert_eq!("", get_extension_for_media_type(None));
    assert_eq!("", ext("application/tika-bogus-xyz"));
}

// Java: EmbeddedDocumentUtilExtensionTest#testLookupDoesNotPolluteRegistry
#[test]
fn test_lookup_does_not_pollute_registry() {
    let mime_types = MimeTypes::get_default_mime_types();
    let before = mime_types.get_media_type_registry().types().len();
    for i in 0..50 {
        ext(&format!("text/plain; charset=made-up-{i}"));
    }
    assert_eq!(before, mime_types.get_media_type_registry().types().len());
    assert_eq!(".txt", ext("text/plain; charset=made-up-0"));
}

// Java: EmbeddedDocumentUtilExtensionTest#testGeneratedResourceNameKeepsExtension
#[test]
fn test_generated_resource_name_keeps_extension() {
    assert_eq!(
        "embedded-2.p7m",
        generate_resource_name(
            EmbeddedResourcePrefix::Embedded,
            2,
            Some("application/pkcs7-mime; smime-type=signed-data")
        )
    );
    assert_eq!(
        "image-0.png",
        generate_resource_name(EmbeddedResourcePrefix::Image, 0, Some("image/png"))
    );
}

// Java: EmbeddedDocumentUtilExtensionTest#testDeclaredUnregisteredTypeIsNotOverwritten
#[test]
fn test_declared_unregistered_type_is_not_overwritten() {
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "application/tika-bogus-xyz");
    let context = ParseContext::new();
    let mut tis = TikaInputStream::from_bytes(b"%PDF-1.4\n".to_vec());
    assert_eq!("", get_extension(&mut tis, &mut metadata, &context));
    assert_eq!(
        Some("application/tika-bogus-xyz"),
        metadata.get(&http_headers::CONTENT_TYPE)
    );
}

// Java: EmbeddedDocumentUtilExtensionTest#testDeclaredParameterizedTypeResolvesAndIsPreserved
#[test]
fn test_declared_parameterized_type_resolves_and_is_preserved() {
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_TYPE, "text/plain; charset=UTF-8");
    let context = ParseContext::new();
    let mut tis = TikaInputStream::from_bytes(b"hello".to_vec());
    assert_eq!(".txt", get_extension(&mut tis, &mut metadata, &context));
    assert_eq!(
        Some("text/plain; charset=UTF-8"),
        metadata.get(&http_headers::CONTENT_TYPE)
    );
}

// Java: EmbeddedDocumentUtilExtensionTest#testNormalizePreservesParameters
#[test]
fn test_normalize_preserves_parameters() {
    let with_params = MediaType::parse("text/plain; charset=UTF-8").unwrap();
    assert_eq!(
        with_params,
        MimeTypes::get_default_mime_types()
            .get_media_type_registry()
            .normalize(&with_params)
    );
}

#[test]
fn detected_extension_and_generated_names() {
    // no declared type: the context's detector (none: NoOpDetector) decides
    let mut metadata = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(b"%PDF-1.4\n".to_vec());
    assert_eq!(
        ".bin",
        get_extension(&mut tis, &mut metadata, &ParseContext::new())
    );
    assert_eq!(
        Some("application/octet-stream"),
        metadata.get(&http_headers::CONTENT_TYPE)
    );

    let mut m = Metadata::new();
    set_generated_resource_name(
        &mut m,
        EmbeddedResourcePrefix::Thumbnail,
        3,
        Some("image/png"),
    );
    assert_eq!(
        Some("thumbnail-3.png"),
        m.get(&tika_core_properties::RESOURCE_NAME_KEY)
    );
    assert_eq!(
        Some(true),
        m.get_bool(&tika_core_properties::RESOURCE_NAME_EXTENSION_INFERRED)
    );
    assert_eq!(
        Some("image/png".to_string()),
        normalize_media_type(Some("image/ocr-png"))
    );
    assert_eq!(None, normalize_media_type(None));
}
