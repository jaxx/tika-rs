// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/ReopenableSourceMarkResetTest.java`.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::pattern;
use tika_core::io::{TemporaryResources, TikaInputStream};
use tika_core::java::io::{ByteArrayInputStream, InputStream};
use tika_core::metadata::{Metadata, http_headers};

fn data(size: usize) -> Vec<u8> {
    pattern(size, 7, 3)
}

fn counting(data: &[u8], metadata: &Metadata) -> (TikaInputStream, Arc<AtomicUsize>) {
    let opens = Arc::new(AtomicUsize::new(0));
    let o = opens.clone();
    let d = Arc::new(data.to_vec());
    let tis = TikaInputStream::from_opener(
        move || {
            o.fetch_add(1, Ordering::SeqCst);
            Ok(ByteArrayInputStream::with_range(d.clone(), 0, usize::MAX))
        },
        Some(TemporaryResources::new()),
        Some(metadata),
    );
    (tis, opens)
}

// Java: ReopenableSourceMarkResetTest#resetWithinLimitDoesNotReopen
#[test]
fn reset_within_limit_does_not_reopen() {
    let d = data(64 * 1024);
    let (mut tis, opens) = counting(&d, &Metadata::new());
    let mut buf = vec![0u8; 400];
    assert_eq!(100, tis.read_n_bytes_into(&mut buf[..100]).unwrap());
    assert_eq!(1, opens.load(Ordering::SeqCst));
    for _ in 0..500 {
        tis.mark(1000);
        assert_eq!(400, tis.read_n_bytes_into(&mut buf).unwrap());
        tis.reset().unwrap();
    }
    assert_eq!(
        1,
        opens.load(Ordering::SeqCst),
        "500 resets within the limit must not re-open"
    );
    assert_eq!(
        Some(d[100]),
        tis.read_byte().unwrap(),
        "positioned at the mark after reset"
    );
    tis.mark(100);
    // far past the limit and the stream's buffer: the mark is gone, the source re-opens
    tis.read_n_bytes_into(&mut vec![0u8; 32 * 1024]).unwrap();
    tis.reset().unwrap();
    assert_eq!(
        2,
        opens.load(Ordering::SeqCst),
        "past the limit the source re-opens, once"
    );
    assert_eq!(
        Some(d[101]),
        tis.read_byte().unwrap(),
        "and lands on the mark"
    );
}

// Java: ReopenableSourceMarkResetTest#hugeReadlimitDoesNotBufferWithoutBound
#[test]
fn huge_readlimit_does_not_buffer_without_bound() {
    let d = data(4 * 1024 * 1024);
    let (mut tis, opens) = counting(&d, &Metadata::new());
    assert_eq!(Some(d[0]), tis.read_byte().unwrap());
    tis.mark(i32::MAX as usize);
    tis.read_n_bytes_into(&mut vec![0u8; 3 * 1024 * 1024])
        .unwrap();
    tis.reset().unwrap();
    assert_eq!(
        2,
        opens.load(Ordering::SeqCst),
        "beyond the 1 MB cap a reset re-opens rather than buffer"
    );
    assert_eq!(Some(d[1]), tis.read_byte().unwrap());
}

// Java: ReopenableSourceMarkResetTest#resetAfterRetentionLandsOnTheMark
#[test]
fn reset_after_retention_lands_on_the_mark() {
    let d = data(64 * 1024);
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_LENGTH, d.len().to_string().as_str());
    let (mut tis, _) = counting(&d, &metadata);
    tis.read_n_bytes_into(&mut [0u8; 100]).unwrap();
    tis.mark(1000);
    tis.read_n_bytes_into(&mut [0u8; 400]).unwrap();
    assert!(
        tis.try_retain_in_memory().unwrap(),
        "64 KB is retained without a budget"
    );
    tis.reset().unwrap();
    assert_eq!(
        Some(d[100]),
        tis.read_byte().unwrap(),
        "reset lands on the mark, not where retention happened"
    );
}

// Java: ReopenableSourceMarkResetTest#markBeforeAnyReadDoesNotReopen
#[test]
fn mark_before_any_read_does_not_reopen() {
    let d = data(1024);
    let (mut tis, opens) = counting(&d, &Metadata::new());
    tis.mark(10);
    assert_eq!(Some(d[0]), tis.read_byte().unwrap());
    tis.reset().unwrap();
    assert_eq!(Some(d[0]), tis.read_byte().unwrap());
    assert_eq!(
        1,
        opens.load(Ordering::SeqCst),
        "a mark before the first read is held in the stream"
    );
}

// Java: ReopenableSourceMarkResetTest#markBeforeAnyReadStillResets
#[test]
fn mark_before_any_read_still_resets() {
    let d = data(1024);
    let (mut tis, _) = counting(&d, &Metadata::new());
    tis.mark(10);
    assert_eq!(Some(d[0]), tis.read_byte().unwrap());
    tis.reset().unwrap();
    assert_eq!(Some(d[0]), tis.read_byte().unwrap());
}
