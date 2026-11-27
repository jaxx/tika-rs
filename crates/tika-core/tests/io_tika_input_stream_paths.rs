// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/TikaInputStreamPathsTest.java`.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use common::{Probe, TempDir, pattern, read_all, read_channel};
use tika_core::io::{CacheMemoryBudget, TemporaryResources, TikaInputStream};
use tika_core::java::io::{ByteArrayInputStream, InputStream};
use tika_core::metadata::{Metadata, http_headers};

const MB: usize = 1024 * 1024;

fn data(size: usize) -> Vec<u8> {
    pattern(size, 13, 5)
}

fn tmp(dir: &TempDir) -> TemporaryResources {
    let tmp = TemporaryResources::new();
    tmp.set_temporary_file_directory(Some(dir.path().to_path_buf()));
    tmp
}

fn probe_stream(d: Vec<u8>, fail_at: u64, tmp: TemporaryResources) -> TikaInputStream {
    TikaInputStream::from_stream(Probe::new(d, fail_at), Some(tmp), Some(&Metadata::new()))
}

fn declaring(len: usize) -> Metadata {
    let mut md = Metadata::new();
    md.set(&http_headers::CONTENT_LENGTH, len.to_string().as_str());
    md
}

fn shared(d: Vec<u8>) -> Arc<Vec<u8>> {
    Arc::new(d)
}

fn bytes(d: &Arc<Vec<u8>>) -> ByteArrayInputStream {
    ByteArrayInputStream::with_range(d.clone(), 0, usize::MAX)
}

// Java: TikaInputStreamPathsTest#failureMidReadReleasesBudgetFilesAndStream
#[test]
fn failure_mid_read_releases_budget_files_and_stream() {
    let dir = TempDir::new();
    let budget = Arc::new(CacheMemoryBudget::new(64 * MB as i64));
    let probe = Probe::new(data(3 * MB), 2 * MB as u64);
    let closes = probe.closes.clone();
    let mut tis = TikaInputStream::from_stream(probe, Some(tmp(&dir)), Some(&Metadata::new()));
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    assert!(read_all(&mut tis).is_err());
    assert!(
        budget.reserved_bytes() > 0,
        "the cache grew past the floor before the failure"
    );
    tis.close().unwrap();
    assert_eq!(0, budget.reserved_bytes());
    assert_eq!(0, dir.file_count());
    assert_eq!(
        1,
        closes.load(Ordering::SeqCst),
        "the wrapped stream is closed once"
    );
}

// Java: TikaInputStreamPathsTest#spillIsCleanedUpAndReplaysTheSameBytes
#[test]
fn spill_is_cleaned_up_and_replays_the_same_bytes() {
    let dir = TempDir::new();
    let d = data(3 * MB);
    let mut tis = probe_stream(d.clone(), 0, tmp(&dir));
    tis.enable_rewind_with(None).unwrap();
    tis.mark(1000);
    assert_eq!(d, read_all(&mut tis).unwrap(), "first pass");
    assert!(tis.has_file(), "past the threshold the cache spilled");
    assert_eq!(1, dir.file_count());
    tis.reset().unwrap();
    assert_eq!(
        Some(d[0]),
        tis.read_byte().unwrap(),
        "reset across the spill lands on the mark"
    );
    tis.rewind().unwrap();
    assert_eq!(
        d,
        read_all(&mut tis).unwrap(),
        "second pass, from the spill"
    );
    assert_eq!(d.len() as i64, tis.get_length().unwrap());
    assert!(tis.has_reliable_length());
    tis.close().unwrap();
    tis.close().unwrap();
    assert_eq!(
        0,
        dir.file_count(),
        "spill deleted on close, double close harmless"
    );
}

// Java: TikaInputStreamPathsTest#channelsFromEverySourceCloseWithTheStream
#[test]
fn channels_from_every_source_close_with_the_stream() {
    let dir = TempDir::new();
    let d = shared(data(3 * MB));
    // spilled cache
    let mut caching = probe_stream(d.to_vec(), 0, tmp(&dir));
    caching.enable_rewind_with(None).unwrap();
    let mut c1 = caching.get_seekable_byte_channel().unwrap();
    assert_eq!(*d, read_channel(&mut c1));
    caching.close().unwrap();
    assert!(
        !c1.is_open(),
        "a spill-file channel is the stream's to close"
    );
    // re-openable, spilled (no budget: over the floor it cannot be retained)
    let d2 = d.clone();
    let mut reopen = TikaInputStream::from_opener(
        move || Ok(bytes(&d2)),
        Some(tmp(&dir)),
        Some(&declaring(d.len())),
    );
    let mut c2 = reopen.get_seekable_byte_channel().unwrap();
    assert_eq!(*d, read_channel(&mut c2));
    reopen.close().unwrap();
    assert!(
        !c2.is_open(),
        "a re-openable source's spill channel is the stream's to close"
    );
    // file
    let file = dir.path().join("f.bin");
    std::fs::write(&file, &*d).unwrap();
    let mut fs = TikaInputStream::from_path(&file).unwrap();
    let mut c3 = fs.get_seekable_byte_channel().unwrap();
    assert_eq!(*d, read_channel(&mut c3));
    fs.close().unwrap();
    assert!(!c3.is_open(), "a file channel is the stream's to close");
}

// Java: TikaInputStreamPathsTest#reopenableFailureMidRetentionReleasesTheReservation
#[test]
fn reopenable_failure_mid_retention_releases_the_reservation() {
    let dir = TempDir::new();
    let budget = Arc::new(CacheMemoryBudget::new(64 * MB as i64));
    let d = data(3 * MB);
    let len = d.len();
    let mut tis = TikaInputStream::from_opener(
        move || Ok(Probe::new(d.clone(), 2 * MB as u64)),
        Some(tmp(&dir)),
        Some(&declaring(len)),
    );
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    assert!(tis.try_retain_in_memory().is_err());
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "a failed drain returns what it reserved"
    );
    tis.close().unwrap();
    assert_eq!(0, budget.reserved_bytes());
    assert_eq!(0, dir.file_count());
}

// Java: TikaInputStreamPathsTest#unknownLengthOverTheFloorOpensTheSourceTwice
#[test]
fn unknown_length_over_the_floor_opens_the_source_twice() {
    let dir = TempDir::new();
    let d = shared(data(2 * MB));
    let opens = Arc::new(AtomicUsize::new(0));
    let (o, d2) = (opens.clone(), d.clone());
    let mut tis = TikaInputStream::from_opener(
        move || {
            o.fetch_add(1, Ordering::SeqCst);
            Ok(bytes(&d2))
        },
        Some(tmp(&dir)),
        Some(&Metadata::new()),
    );
    let ch = tis.get_seekable_byte_channel().unwrap();
    assert_eq!(d.len() as u64, ch.size().unwrap());
    ch.close();
    // a doomed in-memory attempt up to the floor, then the spool: known cost, pinned here
    assert_eq!(2, opens.load(Ordering::SeqCst));
    tis.close().unwrap();
}

// Java: TikaInputStreamPathsTest#pinnedChannelSurvivesASpill
#[test]
fn pinned_channel_survives_a_spill() {
    let dir = TempDir::new();
    let budget = Arc::new(CacheMemoryBudget::new(2 * MB as i64));
    let d = data(4 * MB);
    let mut tis = probe_stream(d.clone(), 0, tmp(&dir));
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    // the channel drains everything: 4 MB does not fit a 2 MB budget, so it spills
    let mut ch = tis.get_seekable_byte_channel().unwrap();
    assert_eq!(d, read_channel(&mut ch));
    ch.close();
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "spilled: nothing stays reserved"
    );
    assert_eq!(
        d,
        read_all(&mut tis).unwrap(),
        "the stream still reads the whole source"
    );
    tis.close().unwrap();
    assert_eq!(0, dir.file_count());
}

// Java: TikaInputStreamPathsTest#inMemoryChannelIsClosedWithTheStream
#[test]
fn in_memory_channel_is_closed_with_the_stream() {
    let dir = TempDir::new();
    let budget = Arc::new(CacheMemoryBudget::new(64 * MB as i64));
    let d = data(3 * MB);
    let mut tis = probe_stream(d.clone(), 0, tmp(&dir));
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    let mut ch = tis.get_seekable_byte_channel().unwrap();
    assert!(budget.reserved_bytes() > 0);
    assert_eq!(d, read_channel(&mut ch));
    tis.close().unwrap(); // a parser that failed before closing its channel
    assert!(!ch.is_open());
    assert_eq!(0, budget.reserved_bytes(), "the pin goes with the stream");
    ch.close();
    assert_eq!(
        0,
        budget.reserved_bytes(),
        "closing it again releases nothing twice"
    );
}

// Java: TikaInputStreamPathsTest#failedReopenDoesNotOrphanTheFreshStream
#[test]
fn failed_reopen_does_not_orphan_the_fresh_stream() {
    let dir = TempDir::new();
    let full = data(64 * 1024);
    let truncated = data(100);
    let opens = Arc::new(AtomicUsize::new(0));
    let streams: Arc<Mutex<Vec<Arc<AtomicUsize>>>> = Arc::default();
    let (o, s) = (opens.clone(), streams.clone());
    let mut tis = TikaInputStream::from_opener(
        move || {
            let n = o.fetch_add(1, Ordering::SeqCst);
            let p = Probe::new(
                if n == 0 {
                    full.clone()
                } else {
                    truncated.clone()
                },
                0,
            );
            s.lock().unwrap().push(p.closes.clone());
            Ok(p)
        },
        Some(tmp(&dir)),
        Some(&Metadata::new()),
    );
    tis.read_n_bytes_into(&mut [0u8; 1000]).unwrap();
    tis.mark(10);
    tis.read_n_bytes_into(&mut vec![0u8; 32 * 1024]).unwrap(); // past the limit: reset must reopen
    assert!(
        tis.reset().is_err(),
        "the re-opened source is too short to skip to the mark"
    );
    assert_eq!(2, opens.load(Ordering::SeqCst));
    assert_eq!(
        1,
        streams.lock().unwrap()[1].load(Ordering::SeqCst),
        "the stream the failed re-open left behind is closed"
    );
    tis.close().unwrap();
}

// Java: TikaInputStreamPathsTest#fileSourceMarkResetAndChannelDoNotMovePosition
#[test]
fn file_source_mark_reset_and_channel_do_not_move_position() {
    let dir = TempDir::new();
    let d = data(64 * 1024);
    let file = dir.path().join("g.bin");
    std::fs::write(&file, &d).unwrap();
    let mut tis = TikaInputStream::from_path(&file).unwrap();
    tis.read_n_bytes_into(&mut [0u8; 100]).unwrap();
    tis.mark(1000);
    tis.read_n_bytes_into(&mut [0u8; 400]).unwrap();
    let ch = tis.get_seekable_byte_channel().unwrap();
    assert_eq!(d.len() as u64, ch.size().unwrap());
    ch.close();
    assert_eq!(500, tis.get_position());
    tis.reset().unwrap();
    assert_eq!(Some(d[100]), tis.read_byte().unwrap());
    assert_eq!(101, tis.get_position());
    tis.mark(10);
    tis.read_n_bytes_into(&mut vec![0u8; 32 * 1024]).unwrap(); // past the limit: reopen path
    tis.reset().unwrap();
    assert_eq!(Some(d[101]), tis.read_byte().unwrap());
}

// Java: TikaInputStreamPathsTest#passthroughRefusesLateRewindButReadsCorrectly
#[test]
fn passthrough_refuses_late_rewind_but_reads_correctly() {
    let dir = TempDir::new();
    let d = data(64 * 1024);
    let mut tis = probe_stream(d.clone(), 0, tmp(&dir));
    tis.read_n_bytes_into(&mut [0u8; 10]).unwrap();
    assert!(
        tis.enable_rewind_with(None).is_err(),
        "rewind must be enabled at 0"
    );
    assert!(tis.get_path().is_err(), "no spool from mid-stream");
    tis.mark(100);
    tis.read_n_bytes_into(&mut [0u8; 50]).unwrap();
    tis.reset().unwrap();
    assert_eq!(
        Some(d[10]),
        tis.read_byte().unwrap(),
        "passthrough mark/reset is the buffer's"
    );
    tis.close().unwrap();
    assert_eq!(0, dir.file_count());
}

// Java: TikaInputStreamPathsTest#lengthIsMeasuredAtEofWithoutASpill
#[test]
fn length_is_measured_at_eof_without_a_spill() {
    let dir = TempDir::new();
    let d = data(5000);
    // lying declared length, cache mode
    let mut lying = Metadata::new();
    lying.set(&http_headers::CONTENT_LENGTH, "4000");
    let mut tis =
        TikaInputStream::from_stream(Probe::new(d.clone(), 0), Some(tmp(&dir)), Some(&lying));
    tis.enable_rewind_with(None).unwrap();
    assert!(!tis.has_reliable_length());
    read_all(&mut tis).unwrap();
    assert_eq!(5000, tis.get_length().unwrap());
    assert!(tis.has_reliable_length());
    assert_eq!(
        0,
        dir.file_count(),
        "the cache knows the size; nothing is spooled to measure it"
    );
    tis.close().unwrap();
    // no declared length, passthrough
    let mut tis = probe_stream(d, 0, tmp(&dir));
    read_all(&mut tis).unwrap();
    assert_eq!(5000, tis.get_length().unwrap());
    assert!(tis.has_reliable_length());
    assert_eq!(0, dir.file_count());
    tis.close().unwrap();
}

// Java: TikaInputStreamPathsTest#retainReportsContentAlreadyInMemory
#[test]
fn retain_reports_content_already_in_memory() {
    let dir = TempDir::new();
    let d = data(5000);
    let mut bytes_tis = TikaInputStream::from_bytes(d.clone());
    assert!(
        bytes_tis.try_retain_in_memory().unwrap(),
        "a byte array is held already"
    );
    bytes_tis.close().unwrap();
    let mut cached = probe_stream(d, 0, tmp(&dir));
    cached.enable_rewind_with(None).unwrap();
    assert!(!cached.try_retain_in_memory().unwrap());
    assert!(!cached.has_reliable_length(), "asking does not drain");
    read_all(&mut cached).unwrap();
    assert!(
        cached.try_retain_in_memory().unwrap(),
        "drained into memory"
    );
    cached.close().unwrap();
    let mut spilled = probe_stream(data(3 * MB), 0, tmp(&dir));
    spilled.enable_rewind_with(None).unwrap();
    read_all(&mut spilled).unwrap();
    assert!(spilled.has_file());
    assert!(!spilled.try_retain_in_memory().unwrap(), "drained to disk");
    spilled.close().unwrap();
    assert_eq!(0, dir.file_count());
}

// Java: TikaInputStreamPathsTest#unknownLengthIsRetainedWhenItFits
#[test]
fn unknown_length_is_retained_when_it_fits() {
    let dir = TempDir::new();
    let d = shared(data(500 * 1024));
    let opens = Arc::new(AtomicUsize::new(0));
    let (o, d2) = (opens.clone(), d.clone());
    let mut tis = TikaInputStream::from_opener(
        move || {
            o.fetch_add(1, Ordering::SeqCst);
            Ok(bytes(&d2))
        },
        Some(tmp(&dir)),
        Some(&Metadata::new()),
    );
    tis.enable_rewind_with(None).unwrap();
    assert!(
        tis.try_retain_in_memory().unwrap(),
        "under the floor it is held without a length"
    );
    assert_eq!(*d, read_all(&mut tis).unwrap());
    tis.rewind().unwrap();
    assert_eq!(*d, read_all(&mut tis).unwrap());
    assert_eq!(
        1,
        opens.load(Ordering::SeqCst),
        "digest and parse read the retained bytes"
    );
    assert_eq!(d.len() as i64, tis.get_length().unwrap());
    tis.close().unwrap();
}

// Java: TikaInputStreamPathsTest#skipAndNullTmpFollowTheContract
#[test]
fn skip_and_null_tmp_follow_the_contract() {
    let d = data(1000);
    let probe = Probe::new(d.clone(), 0);
    let closes = probe.closes.clone();
    let mut tis = TikaInputStream::from_stream(probe, None, Some(&Metadata::new()));
    assert_eq!(0, tis.skip(-1).unwrap());
    assert_eq!(0, tis.skip(0).unwrap());
    assert_eq!(10, tis.skip(10).unwrap());
    assert_eq!(Some(d[10]), tis.read_byte().unwrap());
    tis.close().unwrap();
    assert_eq!(1, closes.load(Ordering::SeqCst));
}

// Java: TikaInputStreamPathsTest#spilledReplayByteAtATimeAndTrimmedReservation
#[test]
fn spilled_replay_byte_at_a_time_and_trimmed_reservation() {
    let dir = TempDir::new();
    let d = data(3 * MB);
    let mut tis = probe_stream(d.clone(), 0, tmp(&dir));
    tis.enable_rewind_with(None).unwrap(); // no budget: spills at 1 MB
    read_all(&mut tis).unwrap();
    tis.rewind().unwrap();
    for (i, &expected) in d.iter().take(20000).enumerate() {
        assert_eq!(
            Some(expected),
            tis.read_byte().unwrap(),
            "byte {i} from the spill window"
        );
    }
    tis.close().unwrap();
    let budget = Arc::new(CacheMemoryBudget::new(64 * MB as i64));
    let mut tis = probe_stream(d, 0, tmp(&dir));
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    read_all(&mut tis).unwrap();
    assert_eq!(
        2 * MB as i64,
        budget.reserved_bytes(),
        "after the drain the reservation is the content over the floor, not the doubled capacity"
    );
    tis.close().unwrap();
    assert_eq!(0, budget.reserved_bytes());
}

// Java: TikaInputStreamPathsTest#tmpClosedFirstThenStream
#[test]
fn tmp_closed_first_then_stream() {
    let dir = TempDir::new();
    let budget = Arc::new(CacheMemoryBudget::new(64 * MB as i64));
    let d = data(3 * MB);
    let tmp = tmp(&dir);
    let mut tis = probe_stream(d, 0, tmp.clone());
    tis.enable_rewind_with(Some(budget.clone())).unwrap();
    read_all(&mut tis).unwrap();
    tmp.close().unwrap();
    assert_eq!(0, budget.reserved_bytes());
    assert_eq!(0, dir.file_count());
    tis.close().unwrap();
    assert_eq!(0, budget.reserved_bytes(), "never negative");
}
