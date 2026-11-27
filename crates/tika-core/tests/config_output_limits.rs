// SPDX-License-Identifier: Apache-2.0

//! The `OutputLimits` part of `LimitsTightenedToTest` (`assertSame` becomes
//! equality: `tightened_to` returns a copy), plus defaults and `toString`.

use tika_core::config::OutputLimits;
use tika_core::parser::ParseContext;

// Java: LimitsTightenedToTest#testOutputLimitsTighterRequestPassesThrough
#[test]
fn test_output_limits_tighter_request_passes_through() {
    let request = OutputLimits::new(1000, false, 50, 500_000, 10);
    assert_eq!(request, request.tightened_to(&OutputLimits::default()));
}

// Java: LimitsTightenedToTest#testOutputLimitsLooserRequestIsClamped
#[test]
fn test_output_limits_looser_request_is_clamped() {
    let ceiling = OutputLimits::new(1000, false, 50, 500_000, 10);
    let request = OutputLimits::new(OutputLimits::UNLIMITED, true, 10_000, i64::MAX, 5);

    let clamped = request.tightened_to(&ceiling);

    assert_eq!(1000, clamped.get_write_limit());
    assert_eq!(50, clamped.get_max_xml_depth());
    assert_eq!(500_000, clamped.get_zip_bomb_threshold());
    // already tighter than the ceiling
    assert_eq!(5, clamped.get_zip_bomb_ratio());
    // not a ceiling: the request's choice stands
    assert!(clamped.is_throw_on_write_limit());
}

// Java: LimitsTightenedToTest#testUnlimitedCeilingAllowsAnyWriteLimit
#[test]
fn test_unlimited_ceiling_allows_any_write_limit() {
    let mut request = OutputLimits::default();
    request.set_write_limit(OutputLimits::UNLIMITED);
    assert_eq!(request, request.tightened_to(&OutputLimits::default()));
}

#[test]
fn defaults_get_and_to_string() {
    let d = OutputLimits::get(None);
    assert_eq!(OutputLimits::default(), d);
    assert_eq!(
        "OutputLimits{writeLimit=-1, throwOnWriteLimit=false, maxXmlDepth=100, \
         maxPackageEntryDepth=20, zipBombThreshold=1000000, zipBombRatio=1000}",
        d.to_string()
    );
    let mut ctx = ParseContext::new();
    assert_eq!(d, OutputLimits::get(Some(&ctx)));
    let mut l = OutputLimits::default();
    l.set_max_package_entry_depth(3);
    ctx.set(Some(l));
    assert_eq!(
        3,
        OutputLimits::get(Some(&ctx)).get_max_package_entry_depth()
    );
}

// Java: LimitsTightenedToTest#testEmbeddedLimits
#[test]
fn test_embedded_limits() {
    use tika_core::config::EmbeddedLimits;
    let ceiling = EmbeddedLimits::new(5, false, 100, false);

    let looser = EmbeddedLimits::new(EmbeddedLimits::UNLIMITED, true, 1000, true);
    let clamped = looser.tightened_to(&ceiling);
    assert_eq!(5, clamped.get_max_depth());
    assert_eq!(100, clamped.get_max_count());
    assert!(clamped.is_throw_on_max_depth());
    assert!(clamped.is_throw_on_max_count());

    let tighter = EmbeddedLimits::new(2, false, 10, false);
    assert_eq!(tighter, tighter.tightened_to(&ceiling));

    // default maxCount is unlimited, so any request count is allowed
    let any_count = EmbeddedLimits::new(5, false, 1_000_000, false);
    assert_eq!(
        any_count,
        any_count.tightened_to(&EmbeddedLimits::new(
            20,
            false,
            EmbeddedLimits::UNLIMITED,
            false
        ))
    );
    assert_eq!(
        "EmbeddedLimits{maxDepth=20, throwOnMaxDepth=false, maxCount=-1, throwOnMaxCount=false}",
        EmbeddedLimits::get(None).to_string()
    );
}
