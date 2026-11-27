// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/ReopenableSourceTest.java`.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{pattern, read_all, read_channel};
use tika_core::io::{
    CacheMemoryBudget, Opener, ReopenableSource, TemporaryResources, TikaInputSource,
};
use tika_core::java::io::{ByteArrayInputStream, InputStream};

const FLOOR: usize = 1024 * 1024; // ReopenableSource IN_MEMORY_FLOOR

/// Java's `tmp` field, closed in `@AfterEach`.
struct Fixture {
    tmp: TemporaryResources,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.tmp.close().unwrap();
    }
}

fn fixture() -> Fixture {
    Fixture {
        tmp: TemporaryResources::new(),
    }
}

fn data(size: usize) -> Vec<u8> {
    pattern(size, 31, 7)
}

fn opener(data: Vec<u8>) -> Opener {
    let data = Arc::new(data);
    Box::new(move || {
        Ok(Box::new(ByteArrayInputStream::with_range(
            data.clone(),
            0,
            usize::MAX,
        )))
    })
}

fn counting_opener(data: &[u8], opens: &Arc<AtomicUsize>) -> Opener {
    let data = Arc::new(data.to_vec());
    let opens = opens.clone();
    Box::new(move || {
        opens.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(ByteArrayInputStream::with_range(
            data.clone(),
            0,
            usize::MAX,
        )))
    })
}

fn source(f: &Fixture, opener: Opener, len: i64, suffix: Option<&str>) -> ReopenableSource {
    ReopenableSource::new(opener, Some(f.tmp.clone()), len, suffix)
}

fn opens() -> Arc<AtomicUsize> {
    Arc::new(AtomicUsize::new(0))
}

fn n(o: &Arc<AtomicUsize>) -> usize {
    o.load(Ordering::SeqCst)
}

// Java: ReopenableSourceTest#testRetainInMemoryServesSequentialReads
#[test]
fn test_retain_in_memory_serves_sequential_reads() {
    let f = fixture();
    let d = data(64 * 1024);
    let o = opens();
    let mut source = source(&f, counting_opener(&d, &o), d.len() as i64, Some(".bin"));
    assert!(source.try_retain_in_memory().unwrap());
    assert_eq!(1, n(&o));
    assert_eq!(d, read_all(&mut source).unwrap());
    source.seek_to(0).unwrap();
    assert_eq!(d, read_all(&mut source).unwrap());
    assert_eq!(
        1,
        n(&o),
        "reads after retention must not re-open the source"
    );
    assert!(!source.has_path(), "retention must not spill");
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testRetainInMemoryIsIdempotent
#[test]
fn test_retain_in_memory_is_idempotent() {
    let f = fixture();
    let d = data(8192);
    let o = opens();
    let mut source = source(&f, counting_opener(&d, &o), d.len() as i64, Some(".bin"));
    assert!(source.try_retain_in_memory().unwrap());
    assert!(source.try_retain_in_memory().unwrap());
    assert_eq!(1, n(&o));
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testRetainInMemoryWithUnknownLength
#[test]
fn test_retain_in_memory_with_unknown_length() {
    // under the floor it is held; over it, with no budget, the attempt stops at the floor
    let small = vec![0u8; 64 * 1024];
    let mut fits = ReopenableSource::new(opener(small.clone()), None, -1, Some(""));
    assert!(fits.try_retain_in_memory().unwrap());
    assert_eq!(small.len() as i64, fits.get_length());
    let big = vec![0u8; 2 * 1024 * 1024];
    let mut over = ReopenableSource::new(opener(big), None, -1, Some(""));
    assert!(!over.try_retain_in_memory().unwrap());
}

// Java: ReopenableSourceTest#testRetainInMemoryRefusedOverFloorWithNoBudget
#[test]
fn test_retain_in_memory_refused_over_floor_with_no_budget() {
    let f = fixture();
    let d = data(FLOOR + 4096);
    let o = opens();
    let mut source = source(&f, counting_opener(&d, &o), d.len() as i64, Some(".bin"));
    assert!(!source.try_retain_in_memory().unwrap());
    assert_eq!(0, n(&o), "a doomed attempt must not read the source");
    assert!(!source.has_path(), "a refusal must not spill");
    assert_eq!(d, read_all(&mut source).unwrap());
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testRetainInMemoryOverFloorWithBudget
#[test]
fn test_retain_in_memory_over_floor_with_budget() {
    let f = fixture();
    let d = data(FLOOR + 4096);
    let o = opens();
    let mut source = source(&f, counting_opener(&d, &o), d.len() as i64, Some(".bin"));
    source
        .enable_rewind(Some(Arc::new(CacheMemoryBudget::new(8 * FLOOR as i64))))
        .unwrap();
    assert!(source.try_retain_in_memory().unwrap());
    assert_eq!(d, read_all(&mut source).unwrap());
    assert_eq!(1, n(&o));
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testRetainInMemoryRefusedWhenBudgetTooSmall
#[test]
fn test_retain_in_memory_refused_when_budget_too_small() {
    let f = fixture();
    let d = data(4 * FLOOR);
    let o = opens();
    let mut source = source(&f, counting_opener(&d, &o), d.len() as i64, Some(".bin"));
    source
        .enable_rewind(Some(Arc::new(CacheMemoryBudget::new(4096))))
        .unwrap();
    assert!(!source.try_retain_in_memory().unwrap());
    assert_eq!(0, n(&o));
    assert!(!source.has_path());
    assert_eq!(d, read_all(&mut source).unwrap());
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testGetPathAfterRetainUsesRetainedBytes
#[test]
fn test_get_path_after_retain_uses_retained_bytes() {
    let f = fixture();
    let d = data(32 * 1024);
    let o = opens();
    let mut source = source(&f, counting_opener(&d, &o), d.len() as i64, Some(".bin"));
    assert!(source.try_retain_in_memory().unwrap());
    let path = source.get_path(None).unwrap();
    assert_eq!(d, std::fs::read(path).unwrap());
    assert_eq!(1, n(&o));
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testReadAndRewindReopens
#[test]
fn test_read_and_rewind_reopens() {
    let f = fixture();
    let d = data(1000);
    let o = opens();
    let mut source = source(&f, counting_opener(&d, &o), d.len() as i64, None);
    source.enable_rewind(None).unwrap();
    assert_eq!(d, read_all(&mut source).unwrap());
    assert_eq!(1, n(&o));
    source.seek_to(0).unwrap();
    assert_eq!(d, read_all(&mut source).unwrap());
    assert_eq!(2, n(&o));
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testMarkReset
#[test]
fn test_mark_reset() {
    let f = fixture();
    let d = data(1000);
    let mut source = source(&f, counting_opener(&d, &opens()), d.len() as i64, None);
    let mut buf = [0u8; 100];
    source.read_n_bytes_into(&mut buf).unwrap();
    source.mark(0);
    source.read_n_bytes_into(&mut buf).unwrap();
    source.reset().unwrap();
    assert_eq!(Some(d[100]), source.read_byte().unwrap());
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testResetWithoutMarkThrows
#[test]
fn test_reset_without_mark_throws() {
    let f = fixture();
    let mut source = source(&f, counting_opener(&data(10), &opens()), 10, None);
    assert!(source.reset().is_err());
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testEnableRewindAfterReadThrows
#[test]
fn test_enable_rewind_after_read_throws() {
    let f = fixture();
    let mut source = source(&f, counting_opener(&data(10), &opens()), 10, None);
    source.enable_rewind(None).unwrap(); // at 0: fine
    source.read_byte().unwrap();
    assert!(source.enable_rewind(None).is_err());
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testGetPathSpillsOnceWithSuffix
#[test]
fn test_get_path_spills_once_with_suffix() {
    let f = fixture();
    let d = data(1000);
    let o = opens();
    let mut source = source(&f, counting_opener(&d, &o), d.len() as i64, Some(".zip"));
    assert!(!source.has_path());
    let p = source.get_path(None).unwrap();
    assert!(source.has_path());
    assert!(p.to_str().unwrap().ends_with(".zip"));
    assert_eq!(1, n(&o));
    assert_eq!(p, source.get_path(None).unwrap());
    assert_eq!(1, n(&o));
    // post-spill reads come from the file, not the opener
    source.seek_to(0).unwrap();
    assert_eq!(d, read_all(&mut source).unwrap());
    assert_eq!(1, n(&o));
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testChannelSmallContentInMemoryAndRetained
#[test]
fn test_channel_small_content_in_memory_and_retained() {
    let f = fixture();
    let d = data(50_000);
    let o = opens();
    let mut source = source(&f, counting_opener(&d, &o), d.len() as i64, None);
    let mut channel = source.get_seekable_byte_channel().unwrap();
    assert!(channel.is_memory());
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    assert_eq!(1, n(&o));
    assert!(!source.has_path());
    // second channel served from the retained buffer -- no re-read
    let mut channel = source.get_seekable_byte_channel().unwrap();
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    assert_eq!(1, n(&o));
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testChannelDoesNotDisturbReadPosition
#[test]
fn test_channel_does_not_disturb_read_position() {
    let f = fixture();
    let d = data(1000);
    let mut source = source(&f, counting_opener(&d, &opens()), d.len() as i64, None);
    let mut buf = [0u8; 10];
    source.read_n_bytes_into(&mut buf).unwrap();
    let mut channel = source.get_seekable_byte_channel().unwrap();
    read_channel(&mut channel);
    channel.close();
    assert_eq!(Some(d[10]), source.read_byte().unwrap());
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testChannelOverFloorWithoutBudgetSpills
#[test]
fn test_channel_over_floor_without_budget_spills() {
    let f = fixture();
    let d = data(FLOOR + 1);
    let o = opens();
    let mut source = source(&f, counting_opener(&d, &o), d.len() as i64, None);
    let channel = source.get_seekable_byte_channel().unwrap();
    assert!(channel.is_file());
    assert_eq!(d.len() as u64, channel.size().unwrap());
    channel.close();
    assert!(source.has_path());
    // declared length routed straight to spill: exactly one full read
    assert_eq!(1, n(&o));
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testChannelOverFloorWithBudgetStaysInMemory
#[test]
fn test_channel_over_floor_with_budget_stays_in_memory() {
    let f = fixture();
    let d = data(FLOOR + 100);
    let budget = Arc::new(CacheMemoryBudget::new(16 * 1024 * 1024));
    let mut source = source(&f, counting_opener(&d, &opens()), d.len() as i64, None);
    source.enable_rewind(Some(budget.clone())).unwrap();
    let mut channel = source.get_seekable_byte_channel().unwrap();
    assert!(channel.is_memory());
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    assert!(!source.has_path());
    assert!(
        budget.reserved_bytes() > 0,
        "capacity beyond the floor is reserved"
    );
    source.close().unwrap();
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "close() releases the retained reservation"
    );
}

// Java: ReopenableSourceTest#testChannelOutlivingSourceHoldsReservation
#[test]
fn test_channel_outliving_source_holds_reservation() {
    let f = fixture();
    let d = data(FLOOR + 100);
    let budget = Arc::new(CacheMemoryBudget::new(16 * 1024 * 1024));
    let mut source = source(&f, counting_opener(&d, &opens()), d.len() as i64, None);
    source.enable_rewind(Some(budget.clone())).unwrap();
    let mut channel = source.get_seekable_byte_channel().unwrap();
    source.close().unwrap();
    assert!(
        budget.reserved_bytes() > 0,
        "reservation must be held while a channel still pins the retained buffer"
    );
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    assert_eq!(0, budget.reserved_bytes(), "last channel close releases");
    channel.close(); // idempotent: no double-release
    assert_eq!(0, budget.reserved_bytes());
}

// Java: ReopenableSourceTest#testChannelBudgetExhaustedSpills
#[test]
fn test_channel_budget_exhausted_spills() {
    let f = fixture();
    let d = data(FLOOR + 2048);
    let budget = Arc::new(CacheMemoryBudget::new(1024)); // too small for beyond-floor
    let mut source = source(&f, counting_opener(&d, &opens()), d.len() as i64, None);
    source.enable_rewind(Some(budget.clone())).unwrap();
    let channel = source.get_seekable_byte_channel().unwrap();
    assert!(channel.is_file());
    assert_eq!(d.len() as u64, channel.size().unwrap());
    channel.close();
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "failed reservation fully released"
    );
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testLyingDeclaredLengthDoesNotReserveOrSpill
#[test]
fn test_lying_declared_length_does_not_reserve_or_spill() {
    let f = fixture();
    let d = data(500);
    let budget = Arc::new(CacheMemoryBudget::new(1024));
    let mut source = source(&f, counting_opener(&d, &opens()), 50 * 1024 * 1024, None);
    source.enable_rewind(Some(budget.clone())).unwrap();
    let mut channel = source.get_seekable_byte_channel().unwrap();
    assert!(channel.is_memory());
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    assert!(!source.has_path());
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "nothing reserved for a 500 byte payload"
    );
    assert_eq!(500, source.get_length());
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testLyingDeclaredLengthCorrected
#[test]
fn test_lying_declared_length_corrected() {
    let f = fixture();
    let d = data(500);
    let o = opens();
    // declared length lies high
    let mut s = source(&f, counting_opener(&d, &o), 400_000, None);
    assert_eq!(400_000, s.get_length());
    let channel = s.get_seekable_byte_channel().unwrap();
    assert_eq!(500, channel.size().unwrap());
    channel.close();
    assert_eq!(
        500,
        s.get_length(),
        "full read overrides the lying declared length"
    );
    s.close().unwrap();
    // declared length lies high, spill path
    let mut s = source(&f, counting_opener(&d, &o), 400_000, None);
    s.get_path(None).unwrap();
    assert_eq!(500, s.get_length());
    s.close().unwrap();
    // declared length lies low: growth still captures everything
    let mut s = source(&f, counting_opener(&d, &o), 100, None);
    let mut channel = s.get_seekable_byte_channel().unwrap();
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    assert_eq!(500, s.get_length());
    s.close().unwrap();
}

// Java: ReopenableSourceTest#testUnknownLengthChannel
#[test]
fn test_unknown_length_channel() {
    let f = fixture();
    let d = data(100_000);
    let mut source = source(&f, counting_opener(&d, &opens()), -1, None);
    assert_eq!(-1, source.get_length());
    let mut channel = source.get_seekable_byte_channel().unwrap();
    assert!(channel.is_memory());
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    assert_eq!(d.len() as i64, source.get_length());
    source.close().unwrap();
}

// Java: ReopenableSourceTest#testEmptyContent
#[test]
fn test_empty_content() {
    let f = fixture();
    let mut source = source(&f, counting_opener(&[], &opens()), 0, None);
    let mut channel = source.get_seekable_byte_channel().unwrap();
    assert_eq!(0, channel.size().unwrap());
    assert_eq!(0, std::io::Read::read(&mut channel, &mut [0u8; 1]).unwrap());
    channel.close();
    source.close().unwrap();
}
