// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/TempBytesBudgetTest.java`.

mod common;

use std::io::Write;
use std::sync::Arc;

use common::{is_temp_limit, panic_msg};
use tika_core::config::TempLimits;
use tika_core::error::TikaError;
use tika_core::io::{TempBytesBudget, TemporaryResources, TikaInputStream};
use tika_core::java::io::ByteArrayInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;

fn context_with(budget: &Arc<TempBytesBudget>) -> ParseContext {
    let mut context = ParseContext::new();
    context.set_arc(Some(budget.clone()));
    context
}

fn is_temp_limit_err(r: tika_core::error::Result<()>) -> bool {
    matches!(r, Err(TikaError::TempLimitReached { .. }))
}

const MB: usize = 1024 * 1024;

type Open = fn(Vec<u8>) -> TikaInputStream;

/// One per source that spools: stream cache, byte array, re-openable.
fn sources() -> [(&'static str, Open); 3] {
    [
        ("stream", |b| {
            TikaInputStream::get(ByteArrayInputStream::new(b))
        }),
        ("array", |b| TikaInputStream::from_bytes(b)),
        ("reopenable", |b| {
            let b = Arc::new(b);
            TikaInputStream::from_opener(
                move || Ok(ByteArrayInputStream::with_range(b.clone(), 0, usize::MAX)),
                Some(TemporaryResources::new()),
                Some(&Metadata::new()),
            )
        }),
    ]
}

fn budget(max: usize) -> Arc<TempBytesBudget> {
    Arc::new(TempBytesBudget::new(max as i64))
}

// Java: TempBytesBudgetTest#testSpoolPastBudgetFails
#[test]
fn test_spool_past_budget_fails() {
    for (name, open) in sources() {
        let budget = budget(MB);
        let mut tis = open(vec![0; 3 * MB]);
        tis.set_temp_budget(Some(budget.clone()));
        assert!(is_temp_limit(&tis.get_path().unwrap_err()), "{name}");
        assert!(budget.reserved_bytes() <= MB as i64, "{name}");
        drop(tis);
        assert_eq!(0, budget.reserved_bytes(), "{name}");
    }
}

// Java: TempBytesBudgetTest#testClosingGivesTheBytesBack
#[test]
fn test_closing_gives_the_bytes_back() {
    for (name, open) in sources() {
        let budget = budget(3 * MB);
        // more in total than the budget, never more than it at once
        for _ in 0..4 {
            let mut tis = open(vec![0; 2 * MB]);
            tis.set_temp_budget(Some(budget.clone()));
            let path = tis.get_path().unwrap();
            assert_eq!(
                2 * MB as u64,
                std::fs::metadata(&path).unwrap().len(),
                "{name}"
            );
            assert_eq!(2 * MB as i64, budget.reserved_bytes(), "{name}");
            drop(tis);
            assert!(!path.exists(), "{name}");
            assert_eq!(0, budget.reserved_bytes(), "{name}");
        }
    }
}

// Java: TempBytesBudgetTest#testStreamsShareOneBudget
#[test]
fn test_streams_share_one_budget() {
    let budget = budget(3 * MB);
    let mut first = TikaInputStream::get(ByteArrayInputStream::new(vec![0; 2 * MB]));
    let mut second = TikaInputStream::get(ByteArrayInputStream::new(vec![0; 2 * MB]));
    first.set_temp_budget(Some(budget.clone()));
    second.set_temp_budget(Some(budget.clone()));
    first.get_path().unwrap();
    assert!(is_temp_limit(&second.get_path().unwrap_err()));
    drop(second);
    drop(first);
    assert_eq!(0, budget.reserved_bytes());
}

// Java: TempBytesBudgetTest#testApplyUsesTheContextsBudget
#[test]
fn test_apply_uses_the_contexts_budget() {
    let mut context = ParseContext::new();
    context.set_arc(TempLimits::new(MB as i64).new_budget());
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(vec![0; 3 * MB]));
    TempLimits::apply(Some(&tis), Some(&context)).unwrap();
    assert!(is_temp_limit(&tis.get_path().unwrap_err()));
}

// Java: TempBytesBudgetTest#testNoBudgetNoLimit
#[test]
fn test_no_budget_no_limit() {
    // limits alone do nothing: only a budget in the context is enforced
    let mut context = ParseContext::new();
    context.set(Some(TempLimits::new(MB as i64)));
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(vec![0; 3 * MB]));
    TempLimits::apply(Some(&tis), Some(&context)).unwrap();
    let path = tis.get_path().unwrap();
    assert_eq!(3 * MB as u64, std::fs::metadata(path).unwrap().len());
    assert!(TempLimits::new(-1).new_budget().is_none());
}

// Java: TempBytesBudgetTest#testFailedSpoolIsFinal
#[test]
fn test_failed_spool_is_final() {
    // all in memory until get_path(), so the first write to the spill file is the one refused
    let budget = budget(MB / 2);
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(vec![0; MB - 200_000]));
    tis.set_temp_budget(Some(budget.clone()));
    assert!(is_temp_limit(&tis.get_path().unwrap_err()));
    // not a file holding only what was written after the failure
    assert!(is_temp_limit(&tis.get_path().unwrap_err()));
    assert!(!tis.has_file());
    drop(tis);
    assert_eq!(0, budget.reserved_bytes());
}

// Java: TempBytesBudgetTest#testCloseDoesNotChargeTheUnflushedTail
#[test]
fn test_close_does_not_charge_the_unflushed_tail() {
    use std::io::Read;
    // spilled at the memory threshold; the last 100 bytes sit in the spill buffer
    let budget = budget(2 * MB + 50);
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(vec![0; 2 * MB + 100]));
    tis.set_temp_budget(Some(budget.clone()));
    tis.enable_rewind().unwrap();
    let mut buffer = vec![0u8; MB];
    while tis.read(&mut buffer).unwrap() != 0 {}
    assert!(budget.reserved_bytes() > 0, "never spilled");
    drop(tis);
    assert!(!budget.is_limit_reached());
    assert_eq!(0, budget.reserved_bytes());
}

// Java: TempBytesBudgetTest#testReachingTheLimitIsFinal
#[test]
fn test_reaching_the_limit_is_final() {
    let budget = budget(MB);
    let context = context_with(&budget);
    let mut big = TikaInputStream::from_bytes(vec![0; 3 * MB]);
    TempLimits::apply(Some(&big), Some(&context)).unwrap();
    assert!(is_temp_limit(&big.get_path().unwrap_err()));
    drop(big);
    assert!(budget.is_limit_reached());
    assert_eq!(0, budget.reserved_bytes());
    // there is room again, but the task has failed
    let mut small = TikaInputStream::from_bytes(vec![0; 1024]);
    assert!(is_temp_limit_err(TempLimits::apply(
        Some(&small),
        Some(&context)
    )));
    small.set_temp_budget(Some(budget.clone()));
    assert!(is_temp_limit(&small.get_path().unwrap_err()));
}

// Java: TempBytesBudgetTest#testChargeFollowsTheFile
#[test]
fn test_charge_follows_the_file() {
    let budget = budget(3 * MB);
    let tmp = TemporaryResources::new();
    tmp.set_temp_budget(Some(budget.clone()));
    let file = tmp.create_temp_file("").unwrap();
    for _ in 0..3 {
        // reopening truncates: 2 MB each time, never 4
        let mut os = tmp.new_output_stream(&file).unwrap();
        os.write_all(&vec![0; 2 * MB]).unwrap();
        os.close().unwrap();
        assert_eq!(2 * MB as i64, budget.reserved_bytes());
    }
    tmp.delete_temp_file(&file).unwrap();
    assert!(!file.exists());
    assert_eq!(0, budget.reserved_bytes());
    tmp.close().unwrap();
    assert!(!budget.is_limit_reached());
}

// Java: TempBytesBudgetTest#testBudgetSetLateCountsWhatWasSpooled
#[test]
fn test_budget_set_late_counts_what_was_spooled() {
    for (name, open) in sources() {
        let roomy = budget(3 * MB);
        let mut tis = open(vec![0; 2 * MB]);
        tis.get_path().unwrap();
        tis.set_temp_budget(Some(roomy.clone()));
        assert_eq!(2 * MB as i64, roomy.reserved_bytes(), "{name}");
        drop(tis);
        assert_eq!(0, roomy.reserved_bytes(), "{name}");

        let tight = budget(MB);
        let context = context_with(&tight);
        let mut tis = open(vec![0; 2 * MB]);
        tis.get_path().unwrap();
        assert!(
            is_temp_limit_err(TempLimits::apply(Some(&tis), Some(&context))),
            "{name}"
        );
        drop(tis);
        assert_eq!(0, tight.reserved_bytes(), "{name}");
    }
}

// Java: TempBytesBudgetTest#testFirstBudgetWins
#[test]
fn test_first_budget_wins() {
    let first = budget(3 * MB);
    let second = budget(3 * MB);
    let tmp = TemporaryResources::new();
    tmp.set_temp_budget(Some(first.clone()));
    tmp.set_temp_budget(Some(second.clone()));
    tmp.set_temp_budget(None);
    let mut os = tmp
        .new_output_stream(&tmp.create_temp_file("").unwrap())
        .unwrap();
    os.write_all(&vec![0; MB]).unwrap();
    os.close().unwrap();
    assert_eq!(MB as i64, first.reserved_bytes());
    assert_eq!(0, second.reserved_bytes());
    tmp.close().unwrap();
    assert_eq!(0, first.reserved_bytes());
}

// Java: TempBytesBudgetTest#testOnlyMinusOneMeansNoLimit
#[test]
fn test_only_minus_one_means_no_limit() {
    assert_eq!(
        "maxTempBytes must be positive, or -1 for no limit: 0",
        panic_msg(|| TempLimits::new(0))
    );
    assert_eq!(
        "maxTempBytes must be positive, or -1 for no limit: -2",
        panic_msg(|| TempLimits::new(-2))
    );
    assert!(
        TempLimits::new(TempLimits::UNLIMITED)
            .new_budget()
            .is_none()
    );
}

// Java: TempBytesBudgetTest#testTightenedTo
#[test]
fn test_tightened_to() {
    let ceiling = TempLimits::new(10);
    assert_eq!(
        10,
        TempLimits::new(-1).tightened_to(&ceiling).max_temp_bytes()
    );
    assert_eq!(
        10,
        TempLimits::new(11).tightened_to(&ceiling).max_temp_bytes()
    );
    assert_eq!(
        5,
        TempLimits::new(5).tightened_to(&ceiling).max_temp_bytes()
    );
    assert_eq!(
        11,
        TempLimits::new(11)
            .tightened_to(&TempLimits::new(-1))
            .max_temp_bytes()
    );
    assert_eq!(
        "TempLimits{maxTempBytes=11}",
        TempLimits::new(11).to_string()
    );
}
