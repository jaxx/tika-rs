// SPDX-License-Identifier: Apache-2.0

//! `RenderSettingsTest`.

use std::panic::catch_unwind;

use tika_core::renderer::{ImageFormat, ImageType, RenderSettings};

// US Letter in points
const W: f64 = 612.0;
const H: f64 = 792.0;

fn panics(f: impl FnOnce() + std::panic::UnwindSafe) -> bool {
    catch_unwind(f).is_err()
}

// Java: RenderSettingsTest#testDpiIsTheTargetWithoutABox
#[test]
fn test_dpi_is_the_target_without_a_box() {
    let s = RenderSettings::defaults();
    assert_eq!(300f32, s.effective_dpi(W, H));
    assert_eq!(2550i64 * 3300, s.estimated_pixels(W, H));
}

// Java: RenderSettingsTest#testBoxIsACeilingNeverAFloor
#[test]
fn test_box_is_a_ceiling_never_a_floor() {
    let mut s = RenderSettings::defaults();
    s.set_max_width(Some(256));
    s.set_max_height(Some(256));
    // 792 pt tall: 256 px is 23.27 dpi, and the page then fills the box exactly
    assert!((s.effective_dpi(W, H) - 23.27).abs() <= 0.01);
    assert_eq!(
        256,
        (H / 72.0 * f64::from(s.effective_dpi(W, H)) + 0.5).floor() as i64
    );
    assert!(s.estimated_pixels(W, H) <= 256 * 256);
    // a box wider than the page at 300 dpi changes nothing
    s.set_max_width(Some(10_000));
    s.set_max_height(Some(10_000));
    assert_eq!(300f32, s.effective_dpi(W, H));
}

// Java: RenderSettingsTest#testOneSidedBoxBindsThatSideOnly
#[test]
fn test_one_sided_box_binds_that_side_only() {
    let mut s = RenderSettings::defaults();
    s.set_max_width(Some(612));
    assert_eq!(72f32, s.effective_dpi(W, H));
    assert_eq!(612i64 * 792, s.estimated_pixels(W, H));
}

// Java: RenderSettingsTest#testMinimumIsCheckedAtTheTargetDpi
#[test]
fn test_minimum_is_checked_at_the_target_dpi() {
    let mut s = RenderSettings::defaults();
    // a hairline rule: 600 x 0.5 pt is 2500 x 2.08 px at 300 dpi, rounded up to 3
    assert!(!s.below_minimum(600.0, 0.5));
    s.set_min_height(Some(4));
    assert!(s.below_minimum(600.0, 0.5));
    // the ceiling does not make a page "small": still judged at 300 dpi
    s.set_max_width(Some(8));
    s.set_max_height(Some(8));
    assert!(!s.below_minimum(W, H));
}

// Java: RenderSettingsTest#testEstimatedPixelsSaturates
#[test]
fn test_estimated_pixels_saturates() {
    let s = RenderSettings::defaults();
    assert_eq!(i64::MAX, s.estimated_pixels(2e9, 2e9));
    assert!(s.exceeds_max_pixels(s.estimated_pixels(2e9, 2e9)));
}

// Java: RenderSettingsTest#testFitScalesBitmapsDownOnly
#[test]
fn test_fit_scales_bitmaps_down_only() {
    let mut s = RenderSettings::defaults();
    assert_eq!([4000, 3000], s.fit(4000, 3000));
    s.set_max_width(Some(400));
    s.set_max_height(Some(400));
    assert_eq!([400, 300], s.fit(4000, 3000));
    assert_eq!([300, 400], s.fit(3000, 4000));
    assert_eq!([40, 30], s.fit(40, 30));
}

// Java: RenderSettingsTest#testOverAppliesSetFieldsOnly
#[test]
fn test_over_applies_set_fields_only() {
    let mut overlay = RenderSettings::new();
    overlay.set_dpi(Some(96));
    overlay.set_image_type(Some(ImageType::Rgb));
    let s = RenderSettings::defaults().over(Some(&overlay));
    assert_eq!(Some(96), s.get_dpi());
    assert_eq!(Some(ImageType::Rgb), s.get_image_type());
    assert_eq!(Some(ImageFormat::Png), s.get_image_format());
    assert_eq!(Some(0.5), s.get_image_quality());
    assert_eq!(Some(2), s.get_min_width());
    // the overlay is untouched and still sparse
    assert_eq!(None, overlay.get_image_format());
    assert_eq!(
        RenderSettings::defaults().get_dpi(),
        RenderSettings::defaults().over(None).get_dpi()
    );
}

// Java: RenderSettingsTest#testEqualityIsFieldWise
#[test]
fn test_equality_is_field_wise() {
    let a = RenderSettings::defaults();
    let mut b = RenderSettings::defaults();
    assert_eq!(a, b);
    assert_eq!(a, a.over(Some(&RenderSettings::new())));
    b.set_max_image_pixels(Some(5));
    assert_ne!(a, b);
}

// Java: RenderSettingsTest#testValidation
#[test]
fn test_validation() {
    assert!(panics(|| RenderSettings::new().set_dpi(Some(0))));
    assert!(panics(|| RenderSettings::new().set_image_quality(Some(1.5))));
    assert!(panics(
        || RenderSettings::new().set_max_image_pixels(Some(0))
    ));
    assert!(panics(|| RenderSettings::new().set_max_width(Some(0))));
    assert!(panics(|| RenderSettings::new().set_max_height(Some(-2))));
    assert!(panics(|| RenderSettings::new().set_min_width(Some(-1))));
    let mut s = RenderSettings::new();
    s.set_max_width(Some(-1));
    s.set_min_width(Some(0));
    assert_eq!(Some(-1), s.get_max_width());
}

// Java: RenderSettingsTest#testTightenedTo
#[test]
fn test_tightened_to() {
    let mut ceiling = RenderSettings::defaults();
    ceiling.set_dpi(Some(150));
    ceiling.set_max_width(Some(2000));
    let mut looser = RenderSettings::defaults();
    looser.set_dpi(Some(1200));
    looser.set_max_image_pixels(Some(i64::from(RenderSettings::NO_LIMIT)));
    let tight = looser.tightened_to(&ceiling);
    assert_eq!(Some(150), tight.get_dpi());
    assert_eq!(Some(100_000_000), tight.get_max_image_pixels());
    // no box asked for, but the operator's box stands
    assert_eq!(Some(2000), tight.get_max_width());
    assert_eq!(Some(RenderSettings::NO_LIMIT), tight.get_max_height());
    let mut tighter = RenderSettings::defaults();
    tighter.set_dpi(Some(72));
    tighter.set_max_width(Some(500));
    // Java: assertSame; here an equal value
    assert_eq!(tighter, tighter.tightened_to(&ceiling));
}

#[test]
fn image_format_names() {
    assert_eq!("png", ImageFormat::Png.get_format_name());
    assert_eq!("tiff", ImageFormat::Tiff.get_format_name());
    assert_eq!("jpeg", ImageFormat::Jpeg.get_format_name());
}
