// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/InMemoryContentViewTest.java`.
//! The view is read-only by type (`ContentView` derefs to `&[u8]`), so the
//! `ReadOnlyBufferException` assertion has no counterpart.

mod common;

use std::sync::Arc;

use common::{TempDir, pattern, read_all};
use tika_core::io::{CacheMemoryBudget, TemporaryResources, TikaInputStream};
use tika_core::java::io::{ByteArrayInputStream, InputStream};
use tika_core::metadata::{Metadata, http_headers};

fn data(len: usize) -> Vec<u8> {
    pattern(len, 31, 7)
}

fn tmp_in(dir: &TempDir) -> TemporaryResources {
    let tmp = TemporaryResources::new();
    tmp.set_temporary_file_directory(Some(dir.path().to_path_buf()));
    tmp
}

fn stream(d: &[u8], tmp: &TemporaryResources, metadata: &Metadata) -> TikaInputStream {
    TikaInputStream::from_stream(
        ByteArrayInputStream::new(d.to_vec()),
        Some(tmp.clone()),
        Some(metadata),
    )
}

// Java: InMemoryContentViewTest#testViewIsExactAndReadOnly
#[test]
fn test_view_is_exact_and_read_only() {
    let d = data(10_000);
    let tmp = TemporaryResources::new();
    let mut tis = stream(&d, &tmp, &Metadata::new());
    tis.enable_rewind_with(None).unwrap();
    let channel = tis.get_seekable_byte_channel().unwrap();
    let view = TikaInputStream::in_memory_content(&channel).unwrap();
    let view = view.expect("small stream-backed content must be served from memory");
    // exact bounds: the cache array is over-allocated, the view must not be
    assert_eq!(d.len(), view.len());
    assert_eq!(&d[..], &view[..]);
    channel.close();
    tmp.close().unwrap();
}

// Java: InMemoryContentViewTest#testViewIsIndependentOfChannelPosition
#[test]
fn test_view_is_independent_of_channel_position() {
    let d = data(5_000);
    let mut tis = TikaInputStream::from_bytes(d.clone());
    let channel = tis.get_seekable_byte_channel().unwrap();
    channel.set_position(4_000).unwrap();
    let view = TikaInputStream::in_memory_content(&channel)
        .unwrap()
        .unwrap();
    assert_eq!(d.len(), view.len());
    assert_eq!(&d[..100], &view[..100]);
    assert_eq!(4_000, channel.position().unwrap());
    channel.close();
}

// Java: InMemoryContentViewTest#testViewSurvivesSpillWhileChannelOpen
#[test]
fn test_view_survives_spill_while_channel_open() {
    let dir = TempDir::new();
    let d = data(20_000);
    let tmp = tmp_in(&dir);
    let mut tis = stream(&d, &tmp, &Metadata::new());
    tis.enable_rewind_with(None).unwrap();
    let channel = tis.get_seekable_byte_channel().unwrap();
    let view = TikaInputStream::in_memory_content(&channel)
        .unwrap()
        .unwrap();
    // spill + close the memory cache underneath the live view
    let spilled = tis.get_path().unwrap();
    assert!(spilled.exists());
    assert_eq!(d.len() as u64, std::fs::metadata(&spilled).unwrap().len());
    assert_eq!(&d[..], &view[..], "view must still read the content");
    tis.rewind().unwrap();
    assert_eq!(d, read_all(&mut tis).unwrap());
    assert_eq!(&d[..], &view[..], "view unaffected by the stream moving");
    channel.close();
    tmp.close().unwrap();
}

// Java: InMemoryContentViewTest#testNullOnceContentIsOnDisk
#[test]
fn test_null_once_content_is_on_disk() {
    // no budget => the cache spills past its 1MB per-object threshold
    let dir = TempDir::new();
    let d = data(3 * 1024 * 1024);
    let tmp = tmp_in(&dir);
    let mut tis = stream(&d, &tmp, &Metadata::new());
    tis.enable_rewind_with(None).unwrap();
    let channel = tis.get_seekable_byte_channel().unwrap();
    assert!(
        TikaInputStream::in_memory_content(&channel)
            .unwrap()
            .is_none(),
        "spilled content has no view"
    );
    assert!(tis.has_file());
    channel.close();
    tmp.close().unwrap();
}

// Java: InMemoryContentViewTest#testNullWhenBudgetIsExhausted
#[test]
fn test_null_when_budget_is_exhausted() {
    let dir = TempDir::new();
    let budget = Arc::new(CacheMemoryBudget::new(4 * 1024 * 1024));
    assert_eq!(
        budget.max_bytes(),
        budget.try_reserve(budget.max_bytes()),
        "precondition"
    );
    let d = data(2 * 1024 * 1024);
    let tmp = tmp_in(&dir);
    let mut tis = stream(&d, &tmp, &Metadata::new());
    tis.enable_rewind_with(Some(budget)).unwrap();
    let channel = tis.get_seekable_byte_channel().unwrap();
    assert!(
        TikaInputStream::in_memory_content(&channel)
            .unwrap()
            .is_none(),
        "over threshold with no room => on disk"
    );
    assert!(tis.has_file());
    channel.close();
    tmp.close().unwrap();
}

// Java: InMemoryContentViewTest#testViewOverReopenableSource
#[test]
fn test_view_over_reopenable_source() {
    let d = Arc::new(data(10_000));
    let tmp = TemporaryResources::new();
    let d2 = d.clone();
    let mut tis = TikaInputStream::from_opener(
        move || Ok(ByteArrayInputStream::with_range(d2.clone(), 0, usize::MAX)),
        Some(tmp.clone()),
        None,
    );
    let channel = tis.get_seekable_byte_channel().unwrap();
    let view = TikaInputStream::in_memory_content(&channel).unwrap();
    let view = view.expect("a re-openable source buffers small content in memory");
    assert_eq!(d.len(), view.len());
    assert_eq!(&d[..], &view[..]);
    channel.close();
    tis.close().unwrap();
    tmp.close().unwrap();
}

// Java: InMemoryContentViewTest#testNullForFileBackedInput
#[test]
fn test_null_for_file_backed_input() {
    let dir = TempDir::new();
    let file = dir.path().join("in.bin");
    std::fs::write(&file, data(100)).unwrap();
    let mut tis = TikaInputStream::from_path(&file).unwrap();
    let channel = tis.get_seekable_byte_channel().unwrap();
    assert!(
        TikaInputStream::in_memory_content(&channel)
            .unwrap()
            .is_none()
    );
    channel.close();
}

// Java: InMemoryContentViewTest#testNoViewFromClosedChannel
#[test]
fn test_no_view_from_closed_channel() {
    let mut tis = TikaInputStream::from_bytes(data(100));
    let channel = tis.get_seekable_byte_channel().unwrap();
    channel.close();
    assert!(TikaInputStream::in_memory_content(&channel).is_err());
}

// Java: InMemoryContentViewTest#testPinHoldsBudgetUntilChannelCloses
#[test]
fn test_pin_holds_budget_until_channel_closes() {
    let d = data(2 * 1024 * 1024);
    let budget = Arc::new(CacheMemoryBudget::new(64 * 1024 * 1024));
    let tmp = TemporaryResources::new();
    let mut tis = stream(&d, &tmp, &Metadata::new());
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    let channel = tis.get_seekable_byte_channel().unwrap();
    assert!(
        TikaInputStream::in_memory_content(&channel)
            .unwrap()
            .is_some(),
        "2MB under a 64MB budget stays in memory"
    );
    assert!(budget.reserved_bytes() > 0);
    channel.close();
    assert!(
        budget.reserved_bytes() > 0,
        "the live cache keeps its reservation"
    );
    let again = tis.get_seekable_byte_channel().unwrap();
    tis.close().unwrap();
    assert!(!again.is_open(), "a channel is the stream's to close");
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "closing the stream releases, pin or no pin"
    );
    tmp.close().unwrap();
}

// Java: InMemoryContentViewTest#testToStringDoesNotMaterializeContent
#[test]
fn test_to_string_does_not_materialize_content() {
    let dir = TempDir::new();
    let d = data(5 * 1024 * 1024);
    let mut metadata = Metadata::new();
    let tmp = tmp_in(&dir);
    let mut tis = stream(&d, &tmp, &metadata);
    tis.enable_rewind_with(None).unwrap();
    // read past the 1MB cache threshold but nowhere near EOF
    assert_eq!(
        2 * 1024 * 1024,
        tis.read_n_bytes(2 * 1024 * 1024).unwrap().len()
    );
    assert!(tis.has_file(), "the cache spilled on its own");
    let rendered = tis.to_string();
    tis.sync_metadata(&mut metadata);
    assert_eq!(
        None,
        metadata.get(&http_headers::CONTENT_LENGTH),
        "to_string must not drain the source into the spill file"
    );
    assert!(
        !rendered.contains(dir.path().to_str().unwrap()),
        "the cache file is still growing, so it is not named"
    );
    // the rest of the stream is still there to read
    assert_eq!(3 * 1024 * 1024, read_all(&mut tis).unwrap().len());
    tmp.close().unwrap();
}

// Java: InMemoryContentViewTest#testToStringNamesTheCacheFileOnceComplete
#[test]
fn test_to_string_names_the_cache_file_once_complete() {
    let dir = TempDir::new();
    let d = data(3 * 1024 * 1024);
    let mut metadata = Metadata::new();
    let tmp = tmp_in(&dir);
    let mut tis = stream(&d, &tmp, &metadata);
    tis.enable_rewind_with(None).unwrap();
    assert_eq!(d.len(), read_all(&mut tis).unwrap().len());
    assert!(tis.has_file(), "the cache spilled");
    assert!(
        tis.to_string().contains(dir.path().to_str().unwrap()),
        "a complete cache file must be nameable without calling get_path()"
    );
    tis.sync_metadata(&mut metadata);
    assert_eq!(
        None,
        metadata.get(&http_headers::CONTENT_LENGTH),
        "and naming it must still not drain or stamp metadata"
    );
    tmp.close().unwrap();
}

// Java: InMemoryContentViewTest#testToStringNamesTheSpillFileOnceItExists
#[test]
fn test_to_string_names_the_spill_file_once_it_exists() {
    let dir = TempDir::new();
    let d = data(3 * 1024 * 1024);
    let tmp = tmp_in(&dir);
    let mut tis = stream(&d, &tmp, &Metadata::new());
    tis.enable_rewind_with(None).unwrap();
    let spilled = tis.get_path().unwrap();
    assert!(tis.to_string().contains(spilled.to_str().unwrap()));
    tmp.close().unwrap();
}

// Java: InMemoryContentViewTest#testToStringNamesARealFile
#[test]
fn test_to_string_names_a_real_file() {
    let dir = TempDir::new();
    let file = dir.path().join("named.bin");
    std::fs::write(&file, data(50)).unwrap();
    let tis = TikaInputStream::from_path(&file).unwrap();
    assert!(tis.to_string().contains(file.to_str().unwrap()));
}
