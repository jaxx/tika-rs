// SPDX-License-Identifier: Apache-2.0

//! `PagesConfigTest`, plus `TextPolicy` and `InputKind`.

use std::panic::catch_unwind;

use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::mime::MediaType;
use tika_core::parser::inference::InputKind;
use tika_core::parser::pages::{Emit, Ocr, OperatorPages, PagesConfig, TextPolicy};
use tika_core::parser::{ParseContext, ParseRecord};
use tika_core::renderer::{ImageType, RenderSettings};

// Java: PagesConfigTest#testDefaultsAreComplete
#[test]
fn test_defaults_are_complete() {
    let d = PagesConfig::defaults();
    assert_eq!(Some(TextPolicy::Auto), d.get_text());
    assert_eq!(Some(300), d.get_render().unwrap().get_dpi());
    assert_eq!(Some(-1), d.get_ocr().unwrap().get_max_pages());
    assert_eq!(
        Some(10),
        d.get_ocr()
            .unwrap()
            .get_auto()
            .unwrap()
            .get_total_chars_per_page()
    );
    assert_eq!(Some(&[InputKind::Text][..]), d.get_inference());
    assert_eq!(Some(false), d.get_emit().unwrap().get_enabled());
    assert!(d.emits_same_image());
}

// Java: PagesConfigTest#testLayersFoldPerField
#[test]
fn test_layers_fold_per_field() {
    let mut deployment = PagesConfig::new();
    let mut render = RenderSettings::new();
    render.set_dpi(Some(200));
    deployment.set_render(Some(render));
    deployment.set_text(Some(TextPolicy::Extract));

    let mut parser = PagesConfig::new();
    let mut emit = Emit::default();
    emit.set_enabled(Some(true));
    emit.set_max_pages(Some(1));
    let mut emitted = RenderSettings::new();
    emitted.set_image_type(Some(ImageType::Rgb));
    emit.set_render(Some(emitted));
    parser.set_emit(Some(emit));

    let mut request = PagesConfig::new();
    let mut request_emit = Emit::default();
    let mut request_emitted = RenderSettings::new();
    request_emitted.set_max_width(Some(256));
    request_emit.set_render(Some(request_emitted));
    request.set_emit(Some(request_emit));

    let mut context = ParseContext::new();
    context.set(Some(deployment.clone()));
    let effective = PagesConfig::resolve(Some(&context), &[Some(&parser), Some(&request)]).unwrap();
    assert_eq!(Some(TextPolicy::Extract), effective.get_text());
    assert_eq!(Some(200), effective.get_render().unwrap().get_dpi());
    assert_eq!(Some(true), effective.get_emit().unwrap().get_enabled());
    assert_eq!(Some(1), effective.get_emit().unwrap().get_max_pages());
    let out = effective.emitted_render();
    // nested overlays accumulate: the parser's imageType and the request's box both hold
    assert_eq!(Some(ImageType::Rgb), out.get_image_type());
    assert_eq!(Some(256), out.get_max_width());
    assert_eq!(Some(200), out.get_dpi());
    assert!(!effective.emits_same_image());
    // the layers are untouched
    assert_eq!(None, parser.get_text());
    assert_eq!(None, request.get_render());
    assert_eq!(Some(TextPolicy::Extract), deployment.get_text());
}

// Java: PagesConfigTest#testNoContextAndNoOverlaysIsDefaults
#[test]
fn test_no_context_and_no_overlays_is_defaults() {
    let effective = PagesConfig::resolve(Some(&ParseContext::new()), &[]).unwrap();
    assert_eq!(Some(TextPolicy::Auto), effective.get_text());
    assert_eq!(Some(300), effective.get_render().unwrap().get_dpi());
    let with_null = PagesConfig::resolve(None, &[None]).unwrap();
    assert_eq!(Some(TextPolicy::Auto), with_null.get_text());
}

// Java: PagesConfigTest#testEmitApplies
#[test]
fn test_emit_applies() {
    let mut emit = Emit::defaults();
    let context = ParseContext::new();
    let top = Metadata::new();
    assert!(!emit.applies(&top, Some(&context)));
    emit.set_enabled(Some(true));
    assert!(emit.applies(&top, Some(&context)));
    assert!(emit.applies(&top, None), "no context is the top level");
    emit.set_resource_types(Some(["THUMBNAIL"]));
    assert!(!emit.applies(&top, Some(&context)));
    let mut thumbnail = Metadata::new();
    thumbnail.set(&tika_core_properties::EMBEDDED_RESOURCE_TYPE, "THUMBNAIL");
    assert!(emit.applies(&thumbnail, Some(&context)));
    assert!(emit.within_budget(50));
    emit.set_max_pages(Some(1));
    assert!(emit.within_budget(1));
    assert!(!emit.within_budget(2));
}

// Java: PagesConfigTest#testEmitMaxDepth
#[test]
fn test_emit_max_depth() {
    let mut emit = Emit::defaults();
    emit.set_enabled(Some(true));
    let mut context = ParseContext::new();
    let record = ParseRecord::new_instance(Some(&context));
    context.set(Some(record));
    let record = || context.get::<ParseRecord>().unwrap();
    let attachment = Metadata::new();
    record().enter_embedded();
    assert!(emit.applies(&attachment, Some(&context)), "-1 is any depth");
    emit.set_max_depth(Some(0));
    assert!(
        !emit.applies(&attachment, Some(&context)),
        "an attachment is depth 1"
    );
    record().exit_embedded();
    assert!(
        emit.applies(&Metadata::new(), Some(&context)),
        "the top-level document is depth 0"
    );
    emit.set_max_depth(Some(1));
    record().enter_embedded();
    assert!(emit.applies(&attachment, Some(&context)));
    record().enter_embedded();
    assert!(!emit.applies(&attachment, Some(&context)), "depth 2");
    assert!(catch_unwind(|| Emit::defaults().set_max_depth(Some(-2))).is_err());
}

// Java: PagesConfigTest#testOverlayIsCopied
#[test]
fn test_overlay_is_copied() {
    let mut mine = PagesConfig::new();
    mine.ocr_mut().auto_mut().set_total_chars_per_page(Some(5));
    mine.emit_mut().render_mut().set_dpi(Some(20));
    let applied = PagesConfig::new().over(Some(&mine));
    mine.ocr_mut().auto_mut().set_total_chars_per_page(Some(99));
    mine.emit_mut().render_mut().set_dpi(Some(99));
    assert_eq!(
        Some(5),
        applied
            .get_ocr()
            .unwrap()
            .get_auto()
            .unwrap()
            .get_total_chars_per_page()
    );
    assert_eq!(
        Some(20),
        applied.get_emit().unwrap().get_render().unwrap().get_dpi()
    );
}

// Java: PagesConfigTest#testValidation
#[test]
fn test_validation() {
    assert!(
        catch_unwind(|| PagesConfig::new().set_inference(Some(vec![InputKind::Images]))).is_err()
    );
    assert!(catch_unwind(|| Emit::default().set_resource_types(Some(["THUMB"]))).is_err());
    assert!(catch_unwind(|| Emit::default().set_max_pages(Some(0))).is_err());
    assert!(catch_unwind(|| Ocr::default().set_max_pages(Some(-3))).is_err());
}

fn request_for(component_name: &str, operator_top: Option<PagesConfig>) -> ParseContext {
    let mut context = ParseContext::new();
    // the parser's block came over the wire
    context.set_json_config_str(component_name, Some("{}"), false);
    context.set(Some(OperatorPages(operator_top)));
    context
}

// Java: PagesConfigTest#testRequestMayNotRaiseRenderLimits
#[test]
fn test_request_may_not_raise_render_limits() {
    let mut request = PagesConfig::new();
    request.render_mut().set_dpi(Some(1200));
    request
        .render_mut()
        .set_max_image_pixels(Some(i64::from(RenderSettings::NO_LIMIT)));
    request.emit_mut().render_mut().set_dpi(Some(2400));
    let pages = PagesConfig::resolve_for(
        Some(&request_for("x-parser", None)),
        "x-parser",
        None,
        Some(&request),
    )
    .unwrap();
    assert_eq!(Some(300), pages.get_render().unwrap().get_dpi());
    assert_eq!(
        Some(100_000_000),
        pages.get_render().unwrap().get_max_image_pixels()
    );
    assert_eq!(Some(300), pages.emitted_render().get_dpi());
}

// Java: PagesConfigTest#testOperatorLayersAreTheCeiling
#[test]
fn test_operator_layers_are_the_ceiling() {
    let mut operator_top = PagesConfig::new();
    operator_top.render_mut().set_dpi(Some(150));
    // this parser's operator overlay allows more than the top-level block
    let mut operator_overlay = PagesConfig::new();
    operator_overlay.render_mut().set_dpi(Some(600));
    let mut request = PagesConfig::new();
    request.render_mut().set_dpi(Some(1200));
    let pages = PagesConfig::resolve_for(
        Some(&request_for("x-parser", Some(operator_top.clone()))),
        "x-parser",
        Some(&operator_overlay),
        Some(&request),
    )
    .unwrap();
    assert_eq!(Some(600), pages.get_render().unwrap().get_dpi());
    request.render_mut().set_dpi(Some(96));
    let pages = PagesConfig::resolve_for(
        Some(&request_for("x-parser", Some(operator_top))),
        "x-parser",
        Some(&operator_overlay),
        Some(&request),
    )
    .unwrap();
    assert_eq!(Some(96), pages.get_render().unwrap().get_dpi());
}

// Java: PagesConfigTest#testNoClampOutsideTheWorker
#[test]
fn test_no_clamp_outside_the_worker() {
    let mut context = ParseContext::new();
    context.set_json_config_str("x-parser", Some("{}"), false);
    let mut request = PagesConfig::new();
    request.render_mut().set_dpi(Some(1200));
    let pages = PagesConfig::resolve_for(Some(&context), "x-parser", None, Some(&request)).unwrap();
    assert_eq!(Some(1200), pages.get_render().unwrap().get_dpi());
}

#[test]
fn trusted_json_does_not_clamp() {
    let mut context = ParseContext::new();
    context.set_json_config_str("x-parser", Some("{}"), true);
    context.set(Some(OperatorPages(None)));
    let mut request = PagesConfig::new();
    request.render_mut().set_dpi(Some(1200));
    let pages = PagesConfig::resolve_for(Some(&context), "x-parser", None, Some(&request)).unwrap();
    assert_eq!(Some(1200), pages.get_render().unwrap().get_dpi());
}

#[test]
fn pages_json_without_a_reader_is_an_error() {
    let mut context = ParseContext::new();
    context.set_json_config_str("pages", Some("{}"), true);
    assert!(PagesConfig::resolve(Some(&context), &[]).is_err());
}

#[test]
fn resource_types_are_normalised() {
    let mut emit = Emit::default();
    emit.set_resource_types(Some(["thumbnail", "Rendering", "THUMBNAIL"]));
    let types: Vec<&str> = emit
        .get_resource_types()
        .unwrap()
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(vec!["THUMBNAIL", "RENDERING"], types);
}

#[test]
fn text_policy_ocrs() {
    assert!(!TextPolicy::Extract.ocrs());
    assert!(TextPolicy::Auto.ocrs());
    assert!(TextPolicy::ExtractAndOcr.ocrs());
    assert!(TextPolicy::Ocr.ocrs());
    assert!(!TextPolicy::None.ocrs());
}

#[test]
fn input_kind_of() {
    let of = |t: &str| InputKind::of(Some(&MediaType::parse(t).unwrap()));
    assert_eq!(Some(InputKind::Images), of("image/png"));
    assert_eq!(Some(InputKind::Media), of("audio/mpeg"));
    assert_eq!(Some(InputKind::Media), of("video/mp4; codecs=x"));
    assert_eq!(None, of("audio/x-mpegurl"));
    assert_eq!(None, of("text/plain"));
    assert_eq!(None, InputKind::of(None));
}
