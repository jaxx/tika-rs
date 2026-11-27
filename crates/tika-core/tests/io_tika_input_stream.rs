// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/TikaInputStreamTest.java`.
//!
//! - `testGetMetadata` uses `get(URL, Metadata)`; a `file:` URL is
//!   `from_path_with` here (URL factories are not ported).
//! - `TikaInputStream.get(tis)` returning the same stream is `from_stream`,
//!   which consumes; the tests call the method on `tis` directly.
//! - Randomized tests use fixed seeds and fewer repeats; SHA-256 digests are
//!   replaced by direct byte comparison (no digest dependency).
//! - `reproduceRandomizedTestFailure` is `#[ignore]`d like Java's `@Disabled`.

mod common;

use std::io::Read;
use std::path::{Path, PathBuf};

use common::{TempDir, read_all, unique};
use tika_core::io::{CachingSource, TemporaryResources, TikaInputSource, TikaInputStream};
use tika_core::java::io::{ByteArrayInputStream, InputStream};
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};

fn str(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

fn create_temp_file(dir: &TempDir, data: &[u8]) -> PathBuf {
    let p = dir.path().join(format!("tika-{}.tmp", unique()));
    std::fs::write(&p, data).unwrap();
    p
}

fn read_n(tis: &mut impl Read, n: usize) -> String {
    let mut buf = vec![0u8; n];
    let got = tis.read(&mut buf).unwrap();
    str(&buf[..got])
}

/// splitmix64; a stand-in for `java.util.Random` with fixed seeds.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn next_int(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
    fn bytes(&mut self, size: usize) -> Vec<u8> {
        (0..size).map(|_| self.next() as u8).collect()
    }
}

#[derive(Clone, Copy, Debug)]
enum BackingType {
    ByteArray,
    File,
    Stream,
}

const TYPES: [BackingType; 3] = [
    BackingType::ByteArray,
    BackingType::File,
    BackingType::Stream,
];
const SIZES: [usize; 7] = [0, 100, 8191, 8192, 8193, 100_000, 2 * 1024 * 1024];

fn create(dir: &TempDir, data: &[u8], backing: BackingType) -> TikaInputStream {
    match backing {
        BackingType::ByteArray => TikaInputStream::from_bytes(data.to_vec()),
        BackingType::File => {
            let p = dir.path().join(format!("test_{}.bin", unique()));
            std::fs::write(&p, data).unwrap();
            TikaInputStream::from_path(&p).unwrap()
        }
        BackingType::Stream => {
            let mut tis = TikaInputStream::get(ByteArrayInputStream::new(data.to_vec()));
            tis.enable_rewind().unwrap();
            tis
        }
    }
}

// Java: TikaInputStreamTest#testFileBased
#[test]
fn test_file_based() {
    let dir = TempDir::new();
    let path = create_temp_file(&dir, b"Hello, World!");
    let mut tis = TikaInputStream::from_path(&path).unwrap();
    assert!(tis.has_file());
    assert!(tis.get_open_container().is_none());
    assert_eq!(
        path,
        tis.get_path().unwrap(),
        "The file returned by the getFile() method should be the file used to instantiate a TikaInputStream"
    );
    assert_eq!("Hello, World!", str(&read_all(&mut tis).unwrap()));
    tis.close().unwrap();
    assert!(
        path.exists(),
        "The close() method must not remove the file used to instantiate a TikaInputStream"
    );
}

// Java: TikaInputStreamTest#testStreamBased
#[test]
fn test_stream_based() {
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(b"Hello, World!".to_vec()));
    assert!(!tis.has_file());
    assert!(tis.get_open_container().is_none());
    let file = tis.get_path().unwrap();
    assert!(file.is_file());
    assert!(tis.has_file());
    assert!(tis.get_open_container().is_none());
    assert_eq!("Hello, World!", str(&std::fs::read(&file).unwrap()));
    assert_eq!(
        "Hello, World!",
        str(&read_all(&mut tis).unwrap()),
        "The contents of the TikaInputStream should not get modified by reading the file first"
    );
    tis.close().unwrap();
    assert!(
        !file.exists(),
        "The close() method must remove the temporary file created by a TikaInputStream"
    );
}

// Java: TikaInputStreamTest#testGetMetadata
#[test]
fn test_get_metadata() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/io/test.txt");
    let mut metadata = Metadata::new();
    TikaInputStream::from_path_with(&path, &mut metadata)
        .unwrap()
        .close()
        .unwrap();
    assert_eq!(
        Some("test.txt"),
        metadata.get(&tika_core_properties::RESOURCE_NAME_KEY)
    );
    assert_eq!(
        Some(std::fs::metadata(&path).unwrap().len().to_string().as_str()),
        metadata.get(&http_headers::CONTENT_LENGTH)
    );
}

// Java: TikaInputStreamTest#testMarkReset
#[test]
fn test_mark_reset() {
    let mut tis = TikaInputStream::from_bytes(b"Hello, World!".to_vec());
    assert_eq!("Hello", read_n(&mut tis, 5));
    tis.mark(100);
    assert_eq!(", ", read_n(&mut tis, 2));
    tis.reset().unwrap();
    assert_eq!(", ", read_n(&mut tis, 2));
}

// Java: TikaInputStreamTest#testMarkResetAtZero
#[test]
fn test_mark_reset_at_zero() {
    let data = b"Hello, World!";
    let mut tis = TikaInputStream::from_bytes(data.to_vec());
    tis.mark(100);
    read_n(&mut tis, data.len());
    tis.reset().unwrap();
    assert_eq!(0, tis.get_position());
    assert_eq!(str(data), read_n(&mut tis, data.len()));
}

// Java: TikaInputStreamTest#testMultipleMarkReset
#[test]
fn test_multiple_mark_reset() {
    let mut tis = TikaInputStream::from_bytes(b"ABCDEFGHIJ".to_vec());
    tis.mark(100);
    assert_eq!("ABC", read_n(&mut tis, 3));
    tis.reset().unwrap();
    tis.mark(100);
    assert_eq!("ABCDE", read_n(&mut tis, 5));
    tis.mark(100);
    assert_eq!("FGH", read_n(&mut tis, 3));
    tis.reset().unwrap();
    assert_eq!("FGH", read_n(&mut tis, 3));
}

// Java: TikaInputStreamTest#testRewind
#[test]
fn test_rewind() {
    let data = b"Hello, World!";
    let mut tis = TikaInputStream::from_bytes(data.to_vec());
    read_n(&mut tis, data.len());
    assert_eq!(data.len() as i64, tis.get_position());
    tis.rewind().unwrap();
    assert_eq!(0, tis.get_position());
    assert_eq!(str(data), read_n(&mut tis, data.len()));
}

// Java: TikaInputStreamTest#testGetPathPreservesPosition
#[test]
fn test_get_path_preserves_position() {
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(b"Hello, World!".to_vec()));
    tis.enable_rewind().unwrap();
    read_n(&mut tis, 5);
    assert_eq!(5, tis.get_position());
    tis.get_path().unwrap();
    assert_eq!(5, tis.get_position());
    assert_eq!(", ", read_n(&mut tis, 2));
}

// Java: TikaInputStreamTest#testFileBackedMarkReset
#[test]
fn test_file_backed_mark_reset() {
    let dir = TempDir::new();
    let mut tis = TikaInputStream::from_path(&create_temp_file(&dir, b"ABCDEFGHIJ")).unwrap();
    assert_eq!("ABC", read_n(&mut tis, 3));
    tis.mark(100);
    assert_eq!("DEFG", read_n(&mut tis, 4));
    tis.reset().unwrap();
    assert_eq!(3, tis.get_position());
    assert_eq!("DEFG", read_n(&mut tis, 4));
}

// Java: TikaInputStreamTest#testSkip
#[test]
fn test_skip() {
    let mut tis = TikaInputStream::from_bytes(b"ABCDEFGHIJ".to_vec());
    tis.skip(3).unwrap();
    assert_eq!(3, tis.get_position());
    assert_eq!("DEFG", read_n(&mut tis, 4));
}

// Java: TikaInputStreamTest#testLargeStreamSpillsToFile
#[test]
fn test_large_stream_spills_to_file() {
    let data = Rng(42).bytes(2 * 1024 * 1024);
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(data.clone()));
    tis.enable_rewind().unwrap();
    let mut buffer = vec![0u8; data.len()];
    tis.read_exact(&mut buffer).unwrap();
    assert_eq!(data, buffer);
    tis.rewind().unwrap();
    assert_eq!(0, tis.get_position());
    let mut again = vec![0u8; data.len()];
    tis.read_exact(&mut again).unwrap();
    assert_eq!(data, again);
}

// Java: TikaInputStreamTest#testResetWithoutMark
#[test]
fn test_reset_without_mark() {
    let mut tis = TikaInputStream::from_bytes(b"Hello".to_vec());
    tis.read_byte().unwrap();
    assert!(tis.reset().is_err());
}

// Java: TikaInputStreamTest#testPeek
#[test]
fn test_peek() {
    let mut tis = TikaInputStream::from_bytes(b"Hello, World!".to_vec());
    let mut peek = [0u8; 5];
    assert_eq!(5, tis.peek(&mut peek).unwrap());
    assert_eq!("Hello", str(&peek));
    assert_eq!(0, tis.get_position());
    assert_eq!("Hello", read_n(&mut tis, 5));
    assert_eq!(5, tis.get_position());
}

// Java: TikaInputStreamTest#testPosition
#[test]
fn test_position() {
    let mut tis = TikaInputStream::from_bytes(b"ABCDEFGHIJ".to_vec());
    assert_eq!(0, tis.get_position());
    tis.read_byte().unwrap();
    assert_eq!(1, tis.get_position());
    read_n(&mut tis, 3);
    assert_eq!(4, tis.get_position());
    tis.skip(2).unwrap();
    assert_eq!(6, tis.get_position());
}

// Java: TikaInputStreamTest#testLength
#[test]
fn test_length() {
    let mut tis = TikaInputStream::from_bytes(b"Hello".to_vec());
    assert!(tis.has_length());
    assert_eq!(5, tis.get_length().unwrap());
}

// Java: TikaInputStreamTest#testCloseShield
#[test]
fn test_close_shield() {
    let mut tis = TikaInputStream::from_bytes(b"Hello".to_vec());
    assert!(!tis.is_close_shield());
    tis.set_close_shield();
    assert!(tis.is_close_shield());
    tis.close().unwrap();
    assert_eq!("Hello", read_n(&mut tis, 5));
    tis.remove_close_shield();
    assert!(!tis.is_close_shield());
    tis.close().unwrap();
}

fn run_randomized_test(dir: &TempDir, size: usize, backing: BackingType, seed: u64) {
    let ctx = format!("size={size}, backingType={backing:?}, seed={seed}");
    let data = Rng(seed).bytes(size);
    let mut tis = create(dir, &data, backing);
    let read = read_all(&mut tis).unwrap();
    assert!(data == read, "Digest mismatch for {ctx}");
    assert_eq!(size, read.len());
    tis.close().unwrap();

    let mut tis = create(dir, &data, backing);
    let read = read_all(&mut tis).unwrap();
    tis.rewind().unwrap();
    let reread = read_all(&mut tis).unwrap();
    assert!(read == reread, "Data mismatch after rewind for {ctx}");
    tis.close().unwrap();
}

// Java: TikaInputStreamTest#testRandomizedSizeAndTypes
#[test]
fn test_randomized_size_and_types() {
    let dir = TempDir::new();
    for seed in 0..10u64 {
        let mut random = Rng(seed);
        let size = random.next_int(2 * 1024 * 1024 + 1);
        let backing = TYPES[random.next_int(TYPES.len())];
        run_randomized_test(&dir, size, backing, seed);
    }
}

// Java: TikaInputStreamTest#testRandomizedSizeStepsAndTypes
#[test]
fn test_randomized_size_steps_and_types() {
    let dir = TempDir::new();
    for (i, size) in SIZES.into_iter().enumerate() {
        for backing in TYPES {
            run_randomized_test(&dir, size, backing, 1000 + i as u64);
        }
    }
}

fn run_randomized_operations_test(dir: &TempDir, size: usize, backing: BackingType, seed: u64) {
    let ctx = format!("size={size}, backingType={backing:?}, seed={seed}");
    let mut random = Rng(seed);
    random.next(); // used for size selection in the calling test
    let data = random.bytes(size);
    let mut tis = create(dir, &data, backing);
    let mut position = 0usize;
    let mut mark_position: Option<usize> = None;
    let num_ops = random.next_int(50) + 10;
    for _ in 0..num_ops {
        let operation = random.next_int(9);
        match operation {
            0 => {
                let actual = tis.read_byte().unwrap();
                if position < size {
                    assert_eq!(
                        Some(data[position]),
                        actual,
                        "Single byte read mismatch at {position}, {ctx}"
                    );
                    position += 1;
                } else {
                    assert_eq!(None, actual, "Expected EOF at {position}, {ctx}");
                }
            }
            1 => {
                let read_len = random.next_int(1000.min(size + 100)) + 1;
                let mut buffer = vec![0u8; read_len];
                let n = tis.read(&mut buffer).unwrap();
                if position >= size {
                    assert_eq!(0, n, "Expected EOF, got {n} bytes, {ctx}");
                } else {
                    assert!(n > 0, "Expected data, {ctx}");
                    assert_eq!(
                        &data[position..position + n],
                        &buffer[..n],
                        "Bulk read mismatch, {ctx}"
                    );
                    position += n;
                }
            }
            2 => {
                let amount = random.next_int(size + 100) as i64;
                let skipped = tis.skip(amount).unwrap();
                assert!(
                    (0..=amount).contains(&skipped),
                    "Skip returned {skipped}, {ctx}"
                );
                position = (position + skipped as usize).min(size);
            }
            3 => {
                tis.mark(random.next_int(size + 100) + 1);
                mark_position = Some(position);
            }
            4 => {
                if let Some(m) = mark_position.take() {
                    tis.reset().unwrap();
                    position = m;
                }
            }
            5 => {
                tis.rewind().unwrap();
                position = 0;
                mark_position = None;
            }
            6 => {
                let path = tis.get_path().unwrap();
                assert!(path.exists(), "Path doesn't exist, {ctx}");
                assert_eq!(
                    size as u64,
                    std::fs::metadata(&path).unwrap().len(),
                    "File size mismatch, {ctx}"
                );
            }
            7 => {
                let mut peek = vec![0u8; random.next_int(100.min(size + 10)) + 1];
                let peeked = tis.peek(&mut peek).unwrap();
                if position >= size {
                    assert_eq!(0, peeked, "Expected EOF on peek, {ctx}");
                } else {
                    assert!(peeked > 0, "Expected data on peek, {ctx}");
                    assert_eq!(
                        &data[position..position + peeked],
                        &peek[..peeked],
                        "Peek mismatch, {ctx}"
                    );
                }
                // peek() uses mark/reset internally, which overwrites any existing mark
                mark_position = None;
            }
            _ => {
                tis.available().unwrap();
            }
        }
        assert_eq!(
            position as i64,
            tis.get_position(),
            "Position mismatch after operation {operation}, {ctx}"
        );
    }
    tis.rewind().unwrap();
    assert_eq!(
        0,
        tis.get_position(),
        "Position should be 0 after rewind, {ctx}"
    );
    assert!(
        data == read_all(&mut tis).unwrap(),
        "Final digest mismatch, {ctx}"
    );
    tis.close().unwrap();
}

// Java: TikaInputStreamTest#testRandomizedOperationsTest
#[test]
fn test_randomized_operations_test() {
    let dir = TempDir::new();
    for seed in 0..3u64 {
        for size in SIZES {
            for backing in TYPES {
                run_randomized_operations_test(&dir, size, backing, seed);
            }
        }
    }
}

// Java: TikaInputStreamTest#reproduceRandomizedTestFailure
#[test]
#[ignore = "Enable this test to reproduce a specific failure using seed from logs"]
fn reproduce_randomized_test_failure() {
    let dir = TempDir::new();
    run_randomized_operations_test(&dir, 1, BackingType::Stream, 1_768_257_360_409);
}

// Java: TikaInputStreamTest#testMarkBeyondStreamLength
#[test]
fn test_mark_beyond_stream_length() {
    let mut tis = TikaInputStream::from_bytes(b"Short".to_vec());
    tis.mark(1000);
    assert_eq!("Short", str(&read_all(&mut tis).unwrap()));
    tis.reset().unwrap();
    assert_eq!(0, tis.get_position());
    assert_eq!("Short", str(&read_all(&mut tis).unwrap()));
}

// Java: TikaInputStreamTest#testSkipBeyondStreamLength
#[test]
fn test_skip_beyond_stream_length() {
    let mut tis = TikaInputStream::from_bytes(b"Short".to_vec());
    assert_eq!(5, tis.skip(1000).unwrap());
    assert_eq!(None, tis.read_byte().unwrap());
}

// Java: TikaInputStreamTest#testMarkResetSkipCombination
#[test]
fn test_mark_reset_skip_combination() {
    let mut tis = TikaInputStream::from_bytes(b"ABCDEFGHIJKLMNOPQRSTUVWXYZ".to_vec());
    tis.mark(100);
    tis.skip(10).unwrap();
    assert_eq!(10, tis.get_position());
    assert_eq!("KLMNO", read_n(&mut tis, 5));
    tis.reset().unwrap();
    assert_eq!(0, tis.get_position());
    assert_eq!("ABCDE", read_n(&mut tis, 5));
}

// Java: TikaInputStreamTest#testFileBackedMarkResetSkip
#[test]
fn test_file_backed_mark_reset_skip() {
    let dir = TempDir::new();
    let f = create_temp_file(&dir, b"ABCDEFGHIJKLMNOPQRSTUVWXYZ");
    let mut tis = TikaInputStream::from_path(&f).unwrap();
    tis.skip(5).unwrap();
    assert_eq!(5, tis.get_position());
    tis.mark(100);
    tis.skip(10).unwrap();
    assert_eq!(15, tis.get_position());
    assert_eq!("PQRST", read_n(&mut tis, 5));
    tis.reset().unwrap();
    assert_eq!(5, tis.get_position());
    assert_eq!("FGHIJ", read_n(&mut tis, 5));
}

fn caching_source(data: &[u8], tmp: &TemporaryResources, stamp_metadata: bool) -> CachingSource {
    CachingSource::new(
        Box::new(ByteArrayInputStream::new(data.to_vec())),
        tmp.clone(),
        -1,
        stamp_metadata,
        None,
    )
}

// Java: TikaInputStreamTest#testCachingSourceUpdatesMetadataOnSpill
// The write-back is deferred: the source reports a pending Content-Length.
#[test]
fn test_caching_source_updates_metadata_on_spill() {
    let tmp = TemporaryResources::new();
    let mut source = caching_source(b"Hello, World!", &tmp, true);
    source.enable_rewind(None).unwrap();
    let mut buffer = [0u8; 13];
    source.read_exact(&mut buffer).unwrap();
    assert_eq!(None, source.take_pending_content_length());
    let path = source.get_path(Some(".tmp")).unwrap();
    assert!(path.exists());
    assert_eq!(Some(13), source.take_pending_content_length());
    source.close().unwrap();
    tmp.close().unwrap();
}

// Java: TikaInputStreamTest#testCachingSourceDoesNotOverwriteExistingMetadata
// Ported through `TikaInputStream::sync_metadata`, which applies the
// write-back only to a blank field.
#[test]
fn test_caching_source_does_not_overwrite_existing_metadata() {
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_LENGTH, "999");
    let tmp = TemporaryResources::new();
    let mut tis = TikaInputStream::from_stream(
        ByteArrayInputStream::new(b"Hello, World!".to_vec()),
        Some(tmp.clone()),
        Some(&metadata),
    );
    tis.enable_rewind().unwrap();
    read_all(&mut tis).unwrap();
    tis.rewind().unwrap();
    tis.get_path().unwrap();
    tis.sync_metadata(&mut metadata);
    assert_eq!(Some("999"), metadata.get(&http_headers::CONTENT_LENGTH));
    tis.close().unwrap();
    tmp.close().unwrap();
}

// Java: TikaInputStreamTest#testCachingSourceSeekTo
#[test]
fn test_caching_source_seek_to() {
    let tmp = TemporaryResources::new();
    let mut source = caching_source(b"ABCDEFGHIJ", &tmp, false);
    source.enable_rewind(None).unwrap();
    assert_eq!("ABCDE", read_n(&mut source, 5));
    source.seek_to(2).unwrap();
    assert_eq!("CDE", read_n(&mut source, 3));
    source.close().unwrap();
    tmp.close().unwrap();
}

// Java: TikaInputStreamTest#testCachingSourceAfterSpill
#[test]
fn test_caching_source_after_spill() {
    let tmp = TemporaryResources::new();
    let mut source = caching_source(b"ABCDEFGHIJ", &tmp, false);
    source.enable_rewind(None).unwrap();
    assert_eq!("ABCDE", read_n(&mut source, 5));
    let path = source.get_path(Some(".tmp")).unwrap();
    assert!(path.exists());
    assert_eq!("FGHIJ", read_n(&mut source, 5));
    source.seek_to(0).unwrap();
    assert_eq!("ABCDEFGHIJ", read_n(&mut source, 10));
    source.close().unwrap();
    tmp.close().unwrap();
}

fn rewind_twice(tis: &mut TikaInputStream) {
    tis.enable_rewind().unwrap();
    assert_eq!("Hello", read_n(tis, 5));
    tis.rewind().unwrap();
    assert_eq!(0, tis.get_position());
    assert_eq!("Hello", read_n(tis, 5));
}

// Java: TikaInputStreamTest#testEnableRewindByteArrayNoOp
#[test]
fn test_enable_rewind_byte_array_no_op() {
    rewind_twice(&mut TikaInputStream::from_bytes(b"Hello, World!".to_vec()));
}

// Java: TikaInputStreamTest#testEnableRewindFileNoOp
#[test]
fn test_enable_rewind_file_no_op() {
    let dir = TempDir::new();
    let f = create_temp_file(&dir, b"Hello, World!");
    rewind_twice(&mut TikaInputStream::from_path(&f).unwrap());
}

// Java: TikaInputStreamTest#testEnableRewindStreamEnablesCaching
#[test]
fn test_enable_rewind_stream_enables_caching() {
    rewind_twice(&mut TikaInputStream::get(ByteArrayInputStream::new(
        b"Hello, World!".to_vec(),
    )));
}

// Java: TikaInputStreamTest#testEnableRewindAfterReadThrows
#[test]
fn test_enable_rewind_after_read_throws() {
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(b"Hello, World!".to_vec()));
    tis.read_byte().unwrap();
    assert_eq!(1, tis.get_position());
    assert!(
        tis.enable_rewind().is_err(),
        "enableRewind() should throw when position != 0"
    );
}

// Java: TikaInputStreamTest#testEnableRewindMultipleCallsNoOp
#[test]
fn test_enable_rewind_multiple_calls_no_op() {
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(b"Hello, World!".to_vec()));
    tis.enable_rewind().unwrap();
    tis.enable_rewind().unwrap();
    tis.enable_rewind().unwrap();
    assert_eq!("Hello, World!", str(&read_all(&mut tis).unwrap()));
    tis.rewind().unwrap();
    assert_eq!("Hello, World!", str(&read_all(&mut tis).unwrap()));
}

// Java: TikaInputStreamTest#testStreamWithoutEnableRewindCannotRewind
#[test]
fn test_stream_without_enable_rewind_cannot_rewind() {
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(b"Hello, World!".to_vec()));
    assert_eq!("Hello", read_n(&mut tis, 5));
    assert!(
        tis.rewind().is_err(),
        "rewind() should fail in passthrough mode after reading"
    );
}

// Java: TikaInputStreamTest#testMarkResetThenEnableRewind
#[test]
fn test_mark_reset_then_enable_rewind() {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut tis = TikaInputStream::get(ByteArrayInputStream::new(alphabet.to_vec()));
    tis.mark(100);
    assert_eq!("ABCDE", read_n(&mut tis, 5));
    tis.reset().unwrap();
    assert_eq!(0, tis.get_position());
    tis.mark(100);
    assert_eq!("ABCDEFGHIJ", read_n(&mut tis, 10));
    tis.reset().unwrap();
    assert_eq!(0, tis.get_position());
    tis.enable_rewind().unwrap();
    assert_eq!("ABCDE", read_n(&mut tis, 5));
    tis.rewind().unwrap();
    assert_eq!(0, tis.get_position());
    assert_eq!(str(alphabet), str(&read_all(&mut tis).unwrap()));
}

// Java: TikaInputStreamTest#testSourceClosedOnceAfterSpill
#[test]
fn test_source_closed_once_after_spill() {
    let closes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let source = common::Probe::counting(vec![0u8; 64], closes.clone());
    let load = || closes.load(std::sync::atomic::Ordering::SeqCst);
    let mut tis = TikaInputStream::get(source);
    let spilled = tis.get_path().unwrap();
    assert_eq!(0, load(), "source must stay open at spill time");
    tis.close().unwrap();
    assert_eq!(
        1,
        load(),
        "close() must close the spilled source exactly once"
    );
    assert!(!spilled.exists(), "temp file must be deleted on close");
}

// Java: TikaInputStreamTest#testTmpCloseReleasesSpilledFileHandle
#[test]
fn test_tmp_close_releases_spilled_file_handle() {
    let tmp = TemporaryResources::new();
    let mut source = caching_source(b"ABCDEFGHIJ", &tmp, false);
    let spilled = source.get_path(Some(".tmp")).unwrap();
    assert_eq!(Some(b'A'), source.read_byte().unwrap());
    tmp.close().unwrap();
    assert!(!spilled.exists(), "tmp.close() must delete the spill file");
    assert!(
        source.read_byte().is_err(),
        "tmp.close() must close the handle the spill opened on that file"
    );
}

// Java: TikaInputStreamTest#testTmpCloseReleasesCacheHandlesAfterThresholdSpill
#[test]
fn test_tmp_close_releases_cache_handles_after_threshold_spill() {
    let tmp = TemporaryResources::new();
    let mut source = caching_source(&vec![0u8; 1024 * 1024 + 1], &tmp, false);
    source.enable_rewind(None).unwrap();
    read_all(&mut source).unwrap();
    source.seek_to(0).unwrap();
    assert_eq!(
        Some(0),
        source.read_byte().unwrap(),
        "precondition: reading from the spilled cache"
    );
    tmp.close().unwrap();
    assert!(
        source.read_byte().is_err(),
        "tmp.close() must close the cache's handles on the spill file"
    );
}

// Java: TikaInputStreamTest#testSuffixSurvivesThresholdSpill
#[test]
fn test_suffix_survives_threshold_spill() {
    let mut metadata = Metadata::new();
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, "scan.png");
    let mut tis = TikaInputStream::from_stream(
        ByteArrayInputStream::new(vec![0u8; 1024 * 1024 + 1]),
        None,
        Some(&metadata),
    );
    tis.enable_rewind().unwrap();
    let mut buffer = [0u8; 8192];
    while tis.read(&mut buffer).unwrap() != 0 {}
    tis.rewind().unwrap();
    let path = tis.get_path().unwrap();
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(
        name.ends_with(".png"),
        "threshold spill must keep the original suffix, got: {name}"
    );
}
