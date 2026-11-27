// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/TikaInputStreamOwnershipTest.java`.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Probe, pattern, read_all};
use tika_core::io::{CacheMemoryBudget, TemporaryResources, TikaInputStream};
use tika_core::java::io::{ByteArrayInputStream, InputStream};
use tika_core::metadata::{Metadata, http_headers};

// past StreamCache's 1 MB threshold and ReopenableSource's in-memory floor
const BIG: usize = 3 * 1024 * 1024;

fn data(size: usize) -> Vec<u8> {
    pattern(size, 31, 7)
}

fn budget() -> Arc<CacheMemoryBudget> {
    Arc::new(CacheMemoryBudget::new(64 * 1024 * 1024))
}

// Java: TikaInputStreamOwnershipTest#tmpOwnsTheCacheNotTheCallersStream
#[test]
fn tmp_owns_the_cache_not_the_callers_stream() {
    let budget = budget();
    let closes = Arc::new(AtomicUsize::new(0));
    let raw = Probe::counting(data(BIG), closes.clone());
    let tmp = TemporaryResources::new();
    let mut tis = TikaInputStream::from_stream(raw, Some(tmp.clone()), Some(&Metadata::new()));
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    assert_eq!(BIG, read_all(&mut tis).unwrap().len());
    assert!(
        budget.reserved_bytes() > 0,
        "a cache past the threshold reserves budget"
    );
    tmp.close().unwrap(); // the TikaInputStream itself is never closed
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "disposing tmp must release the cache it created and its reservation"
    );
    assert_eq!(
        0,
        closes.load(Ordering::SeqCst),
        "the caller's stream is not tmp's to close"
    );
}

// Java: TikaInputStreamOwnershipTest#callersTikaInputStreamIsNotRegistered
#[test]
fn callers_tika_input_stream_is_not_registered() {
    let d = data(64);
    let outer = TikaInputStream::from_bytes(d.clone());
    let outer_tmp = outer.temporary_resources().clone();
    let tmp = TemporaryResources::new();
    let mut same = TikaInputStream::from_stream(outer, Some(tmp.clone()), Some(&Metadata::new()));
    assert!(
        same.temporary_resources().same(&outer_tmp),
        "an existing TikaInputStream is returned as-is"
    );
    tmp.close().unwrap();
    assert_eq!(
        d.len(),
        read_all(&mut same).unwrap().len(),
        "closing the scope's tmp must not close a caller-supplied stream"
    );
    same.close().unwrap();
}

// Java: TikaInputStreamOwnershipTest#closingBothWaysReleasesOnce
#[test]
fn closing_both_ways_releases_once() {
    let budget = budget();
    let tmp = TemporaryResources::new();
    let mut tis = TikaInputStream::from_stream(
        ByteArrayInputStream::new(data(BIG)),
        Some(tmp.clone()),
        Some(&Metadata::new()),
    );
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    read_all(&mut tis).unwrap();
    assert!(budget.reserved_bytes() > 0);
    tis.close().unwrap();
    tmp.close().unwrap();
    tis.close().unwrap();
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "released exactly once, never negative"
    );
}

fn reopenable(d: Vec<u8>, tmp: &TemporaryResources) -> TikaInputStream {
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_LENGTH, d.len().to_string().as_str());
    let d = Arc::new(d);
    TikaInputStream::from_opener(
        move || Ok(ByteArrayInputStream::with_range(d.clone(), 0, usize::MAX)),
        Some(tmp.clone()),
        Some(&metadata),
    )
}

// Java: TikaInputStreamOwnershipTest#tmpOwnsAReopenableSourcesRetention
#[test]
fn tmp_owns_a_reopenable_sources_retention() {
    let budget = budget();
    let tmp = TemporaryResources::new();
    let mut tis = reopenable(data(BIG), &tmp);
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    let channel = tis.get_seekable_byte_channel().unwrap();
    assert_eq!(BIG as u64, channel.size().unwrap());
    channel.close();
    assert!(
        budget.reserved_bytes() > 0,
        "retention past the floor reserves budget"
    );
    tmp.close().unwrap(); // the TikaInputStream itself is never closed
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "disposing tmp must release the retained buffer's reservation"
    );
}

// Java: TikaInputStreamOwnershipTest#aPinnedChannelClosesWithTmp
#[test]
fn a_pinned_channel_closes_with_tmp() {
    let budget = budget();
    let tmp = TemporaryResources::new();
    let mut tis = reopenable(data(BIG), &tmp);
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    let channel = tis.get_seekable_byte_channel().unwrap();
    assert!(budget.reserved_bytes() > 0);
    tmp.close().unwrap(); // the scope ends without the channel being closed
    assert!(!channel.is_open(), "the channel is tmp's to close");
    assert_eq!(0, budget.reserved_bytes(), "and its pin is released");
    channel.close();
    assert_eq!(0, budget.reserved_bytes(), "never released twice");
}
