// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/TikaInputStreamChannelTest.java`.

mod common;

use std::sync::Arc;

use common::{TempDir, pattern, read_channel};
use tika_core::io::{CacheMemoryBudget, TikaInputStream};
use tika_core::java::io::{ByteArrayInputStream, InputStream};
use tika_core::metadata::{Metadata, http_headers};

fn data(size: usize) -> Vec<u8> {
    pattern(size, 17, 3)
}

// Java: TikaInputStreamChannelTest#testByteArrayStaysInMemory
#[test]
fn test_byte_array_stays_in_memory() {
    let d = data(10_000);
    let mut tis = TikaInputStream::from_bytes(d.clone());
    let mut channel = tis.get_seekable_byte_channel().unwrap();
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    assert!(
        !tis.has_file(),
        "in-memory content must not be forced to disk"
    );
}

// Java: TikaInputStreamChannelTest#testFileBacked
#[test]
fn test_file_backed() {
    let dir = TempDir::new();
    let d = data(10_000);
    let p = dir.path().join("chan.bin");
    std::fs::write(&p, &d).unwrap();
    let mut tis = TikaInputStream::from_path(&p).unwrap();
    let mut channel = tis.get_seekable_byte_channel().unwrap();
    assert!(channel.is_file());
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
}

// Java: TikaInputStreamChannelTest#testUnreadStreamDrainsAndSetsContentLength
#[test]
fn test_unread_stream_drains_and_sets_content_length() {
    let d = data(10_000);
    let mut metadata = Metadata::new();
    let mut tis =
        TikaInputStream::from_stream(ByteArrayInputStream::new(d.clone()), None, Some(&metadata));
    let mut channel = tis.get_seekable_byte_channel().unwrap();
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    tis.sync_metadata(&mut metadata);
    assert_eq!(
        Some(d.len().to_string().as_str()),
        metadata.get(&http_headers::CONTENT_LENGTH)
    );
    assert_eq!(d.len() as i64, tis.get_length().unwrap());
    // the read position was not disturbed by the drain
    assert_eq!(Some(d[0]), tis.read_byte().unwrap());
}

// Java: TikaInputStreamChannelTest#testPartiallyReadStreamThrows
#[test]
fn test_partially_read_stream_throws() {
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(data(100)));
    tis.read_byte().unwrap();
    assert!(tis.get_seekable_byte_channel().is_err());
}

// Java: TikaInputStreamChannelTest#testPartiallyReadWithRewindEnabledWorks
#[test]
fn test_partially_read_with_rewind_enabled_works() {
    let d = data(100);
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(d.clone()));
    tis.enable_rewind().unwrap();
    tis.read_byte().unwrap();
    let mut channel = tis.get_seekable_byte_channel().unwrap();
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    assert_eq!(Some(d[1]), tis.read_byte().unwrap());
}

// Java: TikaInputStreamChannelTest#testAfterGetPathServesFileChannel
#[test]
fn test_after_get_path_serves_file_channel() {
    let d = data(100);
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(d.clone()));
    tis.get_path().unwrap();
    let mut channel = tis.get_seekable_byte_channel().unwrap();
    assert!(channel.is_file());
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
}

// Java: TikaInputStreamChannelTest#testStreamWithBudgetPastPerObjectThreshold
#[test]
fn test_stream_with_budget_past_per_object_threshold() {
    // over the 1MB per-object threshold: without a budget this drains to a
    // spill file, with a budget it stays in memory
    let d = data(2 * 1024 * 1024);
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(d.clone()));
    let channel = tis.get_seekable_byte_channel().unwrap();
    assert!(channel.is_file());
    channel.close();
    drop(tis);

    let budget = Arc::new(CacheMemoryBudget::new(16 * 1024 * 1024));
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(d.clone()));
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    let mut channel = tis.get_seekable_byte_channel().unwrap();
    assert!(!channel.is_file());
    assert_eq!(d, read_channel(&mut channel));
    channel.close();
    assert!(budget.reserved_bytes() > 0);
    drop(tis);
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "closing the stream releases the reservation"
    );
}
