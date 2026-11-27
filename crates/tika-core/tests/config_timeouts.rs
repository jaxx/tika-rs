// SPDX-License-Identifier: Apache-2.0

//! Ports of `ParseTimeoutTest` and `TimeoutLimitsTest`. Java's
//! `IllegalArgumentException` is a panic; `assertSame` is `Arc::ptr_eq`
//! (or equality, for the value type `TimeoutLimits`).

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tika_core::config::{ParseTimeout, TimeoutLimits};
use tika_core::error::TikaError;
use tika_core::parser::ParseContext;

fn sleep_ms(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

// Java: ParseTimeoutTest#testTimeoutLimitsRejectNegatives
#[test]
fn test_timeout_limits_reject_negatives() {
    let panics = |f: fn()| std::panic::catch_unwind(f).is_err();
    assert!(panics(|| {
        TimeoutLimits::new(-1, 1000);
    }));
    assert!(panics(|| {
        TimeoutLimits::new(1000, -1);
    }));
    assert!(panics(
        || TimeoutLimits::default().set_total_task_timeout_millis(-1)
    ));
    assert!(panics(
        || TimeoutLimits::default().set_progress_timeout_millis(-1)
    ));
}

// Java: ParseTimeoutTest#testTimeoutLimitsClampedTo
#[test]
fn test_timeout_limits_clamped_to() {
    let within = TimeoutLimits::new(1000, 500);
    assert_eq!(within, within.clamped_to(3_600_000));

    let mut over = TimeoutLimits::new(i64::MAX, i64::MAX);
    over.set_throw_on_deadline(true);
    let clamped = over.clamped_to(3_600_000);
    assert_eq!(3_600_000, clamped.get_total_task_timeout_millis());
    assert_eq!(3_600_000, clamped.get_progress_timeout_millis());
    assert!(
        clamped.is_throw_on_deadline(),
        "clamping must preserve throwOnDeadline"
    );

    let mixed = TimeoutLimits::new(7_200_000, 1000);
    let mixed_clamped = mixed.clamped_to(3_600_000);
    assert_eq!(3_600_000, mixed_clamped.get_total_task_timeout_millis());
    assert_eq!(1000, mixed_clamped.get_progress_timeout_millis());
}

// Java: ParseTimeoutTest#testInitialElapsedIsNearZero
#[test]
fn test_initial_elapsed_is_near_zero() {
    let timeout = ParseTimeout::start(&TimeoutLimits::default());
    assert!(timeout.elapsed_millis() >= 0);
    assert!(timeout.elapsed_millis() < 5000);
    assert!(timeout.millis_since_last_progress() >= 0);
    assert!(timeout.millis_since_last_progress() < 5000);
}

// Java: ParseTimeoutTest#testCheckpointResetsMillisSinceLastProgress
#[test]
fn test_checkpoint_resets_millis_since_last_progress() {
    let timeout = ParseTimeout::start(&TimeoutLimits::default());
    sleep_ms(20);
    let before_checkpoint = timeout.millis_since_last_progress();
    assert!(before_checkpoint >= 20);
    timeout.checkpoint();
    assert!(timeout.millis_since_last_progress() < before_checkpoint);
}

// Java: ParseTimeoutTest#testConcurrentCheckpoints
#[test]
fn test_concurrent_checkpoints() {
    let timeout = Arc::new(ParseTimeout::start(&TimeoutLimits::default()));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let t = Arc::clone(&timeout);
            thread::spawn(move || {
                for _ in 0..100 {
                    t.checkpoint();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert!(timeout.millis_since_last_progress() >= 0);
}

// Java: ParseTimeoutTest#testBudgetForNeverExceedsRequested
#[test]
fn test_budget_for_never_exceeds_requested() {
    let timeout = ParseTimeout::start(&TimeoutLimits::new(3_600_000, 60_000));
    assert_eq!(5_000, timeout.budget_for(5_000));
}

// Java: ParseTimeoutTest#testBudgetForClipsToRemaining
#[test]
fn test_budget_for_clips_to_remaining() {
    let timeout = ParseTimeout::start(&TimeoutLimits::new(1_000, 1_000));
    let budget = timeout.budget_for(600_000);
    assert!(
        budget <= 1_000,
        "budget should be clipped to remaining, was {budget}"
    );
    assert!(budget >= 0);
}

// Java: ParseTimeoutTest#testBudgetForNeverGrowsAcrossACompositionChain
#[test]
fn test_budget_for_never_grows_across_a_composition_chain() {
    let timeout = ParseTimeout::start(&TimeoutLimits::new(3_600_000, 60_000));
    assert_eq!(500, timeout.budget_for(500));
}

// Java: ParseTimeoutTest#testRemainingMillisIsNeverNegative
#[test]
fn test_remaining_millis_is_never_negative() {
    let timeout = ParseTimeout::start(&TimeoutLimits::new(1, 1));
    sleep_ms(20);
    assert_eq!(0, timeout.remaining_millis());
    assert_eq!(0, timeout.budget_for(60_000));
}

// Java: ParseTimeoutTest#testHardDeadlineOverflowGuard
#[test]
fn test_hard_deadline_overflow_guard() {
    let timeout = ParseTimeout::start(&TimeoutLimits::new(i64::MAX, 60_000));
    assert_eq!(i64::MAX, timeout.get_total_timeout_millis());
    assert_eq!(i64::MAX, timeout.remaining_millis());
    assert_eq!(60_000, timeout.budget_for(60_000));
}

// Java: ParseTimeoutTest#testGetOrCreateInstallsAndReusesSameInstance
#[test]
fn test_get_or_create_installs_and_reuses_same_instance() {
    let mut context = ParseContext::new();
    let first = ParseTimeout::get_or_create(Some(&mut context));
    let second = ParseTimeout::get_or_create(Some(&mut context));
    assert!(
        Arc::ptr_eq(&first, &second),
        "getOrCreate must be idempotent per context"
    );
    assert!(Arc::ptr_eq(
        &first,
        &context.get_arc::<ParseTimeout>().unwrap()
    ));
}

// Java: ParseTimeoutTest#testGetOrCreateUsesTimeoutLimitsFromContext
#[test]
fn test_get_or_create_uses_timeout_limits_from_context() {
    let mut context = ParseContext::new();
    context.set(Some(TimeoutLimits::new(7_200_000, 300_000)));
    let timeout = ParseTimeout::get_or_create(Some(&mut context));
    assert_eq!(300_000, timeout.get_progress_timeout_millis());
}

// Java: ParseTimeoutTest#testCheckpointStaticWithNullContext
#[test]
fn test_checkpoint_static_with_null_context() {
    ParseTimeout::checkpoint_context(None);
}

// Java: ParseTimeoutTest#testCheckpointStaticWithNoTimeoutInstalled
#[test]
fn test_checkpoint_static_with_no_timeout_installed() {
    let context = ParseContext::new();
    ParseTimeout::checkpoint_context(Some(&context));
    assert!(context.get::<ParseTimeout>().is_none());
}

// Java: ParseTimeoutTest#testCheckpointStaticUpdatesInstalledTimeout
#[test]
fn test_checkpoint_static_updates_installed_timeout() {
    let mut context = ParseContext::new();
    let timeout = ParseTimeout::get_or_create(Some(&mut context));
    sleep_ms(20);
    let before_checkpoint = timeout.millis_since_last_progress();
    assert!(before_checkpoint >= 20);
    ParseTimeout::checkpoint_context(Some(&context));
    assert!(timeout.millis_since_last_progress() < before_checkpoint);
}

// Java: ParseTimeoutTest#testStartRejectsNegativeTotal (TimeoutLimits
// rejects it first, as in Java)
#[test]
#[should_panic(expected = "totalTaskTimeoutMillis must be >= 0, was -1")]
fn test_start_rejects_negative_total() {
    ParseTimeout::start(&TimeoutLimits::new(-1, 1000));
}

// Java: ParseTimeoutTest#testStartRejectsNegativeProgress
#[test]
#[should_panic(expected = "progressTimeoutMillis must be >= 0, was -1")]
fn test_start_rejects_negative_progress() {
    ParseTimeout::start(&TimeoutLimits::new(1000, -1));
}

// Java: ParseTimeoutTest#testStartRejectsZeroProgressWithPositiveTotal
#[test]
#[should_panic(
    expected = "progressTimeoutMillis of 0 with a positive totalTaskTimeoutMillis (1000)"
)]
fn test_start_rejects_zero_progress_with_positive_total() {
    ParseTimeout::start(&TimeoutLimits::new(1000, 0));
}

// Java: ParseTimeoutTest#testStartAcceptsZeroTotalAndZeroProgress
#[test]
fn test_start_accepts_zero_total_and_zero_progress() {
    ParseTimeout::start(&TimeoutLimits::new(0, 0));
}

// Java: ParseTimeoutTest#testStartAllowsZeroAsAnAlreadyExhaustedBudget
#[test]
fn test_start_allows_zero_as_an_already_exhausted_budget() {
    let timeout = ParseTimeout::start(&TimeoutLimits::new(0, 0));
    assert_eq!(0, timeout.remaining_millis());
}

// Java: ParseTimeoutTest#testBudgetForNonPositiveRequestFallsBackToRemainingInsteadOfZero
#[test]
fn test_budget_for_non_positive_request_falls_back_to_remaining_instead_of_zero() {
    let timeout = ParseTimeout::start(&TimeoutLimits::new(60_000, 60_000));
    assert!(timeout.budget_for(0) > 0);
    assert!(timeout.budget_for(-100) > 0);
}

// Java: ParseTimeoutTest#testBudgetForSubSecondRequestIsStillHonored
#[test]
fn test_budget_for_sub_second_request_is_still_honored() {
    let timeout = ParseTimeout::start(&TimeoutLimits::new(60_000, 60_000));
    assert_eq!(500, timeout.budget_for(500));
}

// Java: ParseTimeoutTest#testBudgetForExceedingTotalStillClipsToRemaining
#[test]
fn test_budget_for_exceeding_total_still_clips_to_remaining() {
    let timeout = ParseTimeout::start(&TimeoutLimits::new(1_000, 1_000));
    let budget = timeout.budget_for(600_000);
    assert!(
        budget <= 1_000,
        "budget should still be clipped to remaining, was {budget}"
    );
}

// Java: TimeoutLimitsTest#testZeroProgressWithPositiveTotalFailsInitialize
#[test]
fn test_zero_progress_with_positive_total_fails_initialize() {
    let limits = TimeoutLimits::new(3_600_000, 0);
    let e = limits.initialize().unwrap_err();
    assert!(matches!(e, TikaError::Config { .. }));
    assert!(e.to_string().contains("progressTimeoutMillis"), "{e}");
}

// Java: TimeoutLimitsTest#testZeroZeroIsValid
#[test]
fn test_zero_zero_is_valid() {
    TimeoutLimits::new(0, 0).initialize().unwrap();
    TimeoutLimits::default().initialize().unwrap();
}

// Java: TimeoutLimitsTest#testProgressEqualToTotalIsValid
#[test]
fn test_progress_equal_to_total_is_valid() {
    let limits = TimeoutLimits::new(60_000, 60_000);
    limits.initialize().unwrap();
    ParseTimeout::start(&limits);
}

#[test]
fn timeout_limits_defaults_and_to_string() {
    let d = TimeoutLimits::get(None);
    assert_eq!(
        "TimeoutLimits{totalTaskTimeoutMillis=3600000, progressTimeoutMillis=120000, throwOnDeadline=false}",
        d.to_string()
    );
}
