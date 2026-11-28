// SPDX-License-Identifier: Apache-2.0

//! `DigestSinkTest`: the sink produces what the pull-style digest
//! produces for the same bytes, through every digester shape, and keeps
//! the `DigestSink` contract on every exit.

mod common;

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use common::panic_msg;
use tika_core::digest::{
    CompositeDigester, DigestSink, DigestSinkBody, Digester, InputStreamDigester, MEMORY_THRESHOLD,
    Publish, SinkControl,
};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, http_headers};
use tika_core::parser::ParseContext;

const MD5_KEY: &str = "tk:digest:MD5";
const SHA_KEY: &str = "tk:digest:SHA-256";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn md5() -> InputStreamDigester {
    InputStreamDigester::new("MD5", MD5_KEY, Arc::new(hex))
}

fn sha256() -> InputStreamDigester {
    InputStreamDigester::new("SHA-256", SHA_KEY, Arc::new(hex))
}

fn data(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 131 + 17) as u8).collect()
}

/// `pullOnly`: only `digest`, so its sink is the buffering default.
struct PullOnly(InputStreamDigester);

impl Digester for PullOnly {
    fn digest(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<()> {
        self.0.digest(tis, metadata, context)
    }
}

fn via_stream(digester: &dyn Digester, data: &[u8]) -> Metadata {
    let mut m = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(data.to_vec());
    digester
        .digest(&mut tis, &mut m, &ParseContext::new())
        .unwrap();
    m
}

/// Writes in awkward chunk sizes, single bytes included.
fn via_sink(digester: &dyn Digester, data: &[u8]) -> Metadata {
    let mut m = Metadata::new();
    let context = ParseContext::new();
    let mut sink = digester.digest_sink(&context).unwrap();
    let chunks = [1, 7, 1000, 1, 65536];
    let (mut pos, mut c) = (0, 0);
    while pos < data.len() {
        let len = chunks[c % chunks.len()].min(data.len() - pos);
        c += 1;
        sink.write_all(&data[pos..pos + len]).unwrap();
        pos += len;
    }
    sink.commit();
    sink.close(&mut m, &context).unwrap();
    m
}

/// The tests that count temp files run one at a time.
static TEMP_FILES: Mutex<()> = Mutex::new(());

fn counting_temp_files() -> MutexGuard<'static, ()> {
    TEMP_FILES.lock().unwrap_or_else(|e| e.into_inner())
}

fn temp_files() -> usize {
    std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("apache-tika-"))
        .count()
}

// Java: DigestSinkTest#testStreamingSinkMatchesPullDigest
#[test]
fn test_streaming_sink_matches_pull_digest() {
    let d = md5();
    let data = data(200_000);
    let expected = via_stream(&d, &data);
    let actual = via_sink(&d, &data);
    assert!(expected.get(MD5_KEY).is_some());
    assert_eq!(expected.get(MD5_KEY), actual.get(MD5_KEY));
    assert_eq!(
        Some(data.len().to_string().as_str()),
        actual.get(&http_headers::CONTENT_LENGTH)
    );
}

// Java: DigestSinkTest#testCompositeFansOut
#[test]
fn test_composite_fans_out() {
    let d = CompositeDigester::new(vec![Box::new(md5()), Box::new(sha256())]);
    let data = data(50_000);
    let expected = via_stream(&d, &data);
    let actual = via_sink(&d, &data);
    assert_eq!(expected.get(MD5_KEY), actual.get(MD5_KEY));
    assert_eq!(expected.get(SHA_KEY), actual.get(SHA_KEY));
}

// Java: DigestSinkTest#testMixedCompositeStreamingAndPullOnly
#[test]
fn test_mixed_composite_streaming_and_pull_only() {
    let d = CompositeDigester::new(vec![Box::new(md5()), Box::new(PullOnly(sha256()))]);
    let data = data(30_000);
    let expected = via_stream(&d, &data);
    let actual = via_sink(&d, &data);
    assert_eq!(expected.get(MD5_KEY), actual.get(MD5_KEY));
    assert_eq!(expected.get(SHA_KEY), actual.get(SHA_KEY));
}

// Java: DigestSinkTest#testDefaultBuffersLargeContentThroughATempFile
#[test]
fn test_default_buffers_large_content_through_a_temp_file() {
    let _serial = counting_temp_files();
    let inner = PullOnly(sha256());
    let before = temp_files();
    let data = data(MEMORY_THRESHOLD + 12_345);
    let mut m = Metadata::new();
    let context = ParseContext::new();
    {
        let mut sink = inner.digest_sink(&context).unwrap();
        sink.write_all(&data).unwrap();
        assert_eq!(
            before + 1,
            temp_files(),
            "past the threshold the content is on disk"
        );
        sink.commit();
        sink.close(&mut m, &context).unwrap();
    }
    assert_eq!(before, temp_files(), "spill file must be deleted on close");
    assert_eq!(via_stream(&inner, &data).get(SHA_KEY), m.get(SHA_KEY));
    assert_eq!(
        Some(data.len().to_string().as_str()),
        m.get(&http_headers::CONTENT_LENGTH)
    );
}

// Java: DigestSinkTest#testDefaultBuffersSmallContentWithNoTempFile
#[test]
fn test_default_buffers_small_content_with_no_temp_file() {
    let _serial = counting_temp_files();
    let inner = PullOnly(md5());
    let data = data(1234);
    let mut m = Metadata::new();
    let context = ParseContext::new();
    let before = temp_files();
    let mut sink = inner.digest_sink(&context).unwrap();
    sink.write_all(&data).unwrap();
    assert_eq!(
        before,
        temp_files(),
        "under the threshold nothing may touch disk"
    );
    sink.commit();
    sink.close(&mut m, &context).unwrap();
    assert_eq!(via_stream(&inner, &data).get(MD5_KEY), m.get(MD5_KEY));
}

// Java: DigestSinkTest#testValuesSetOnlyOnCloseAndCloseIsIdempotent
#[test]
fn test_values_set_only_on_close_and_close_is_idempotent() {
    let d = md5();
    let mut m = Metadata::new();
    let context = ParseContext::new();
    let mut sink = d.digest_sink(&context).unwrap();
    sink.write_all(&data(100)).unwrap();
    assert_eq!(None, m.get(MD5_KEY), "writing alone must not publish");
    sink.commit();
    assert_eq!(
        None,
        m.get(MD5_KEY),
        "committing alone must not publish either"
    );
    sink.close(&mut m, &context).unwrap();
    let first = m.get(MD5_KEY).map(str::to_string);
    assert!(first.is_some());
    sink.close(&mut m, &context).unwrap();
    assert_eq!(first.as_deref(), m.get(MD5_KEY));
}

// Java: DigestSinkTest#testCommitAfterCloseThrows
#[test]
fn test_commit_after_close_throws() {
    let d = md5();
    let mut m = Metadata::new();
    let context = ParseContext::new();
    let mut sink = d.digest_sink(&context).unwrap();
    sink.write_all(&data(100)).unwrap();
    sink.close(&mut m, &context).unwrap();
    let msg = panic_msg(|| sink.commit());
    assert_eq!("cannot commit a closed digest sink", msg);
    assert_eq!(None, m.get(MD5_KEY));
}

fn shapes() -> Vec<Box<dyn Digester>> {
    vec![
        Box::new(md5()),
        Box::new(PullOnly(md5())),
        Box::new(CompositeDigester::new(vec![
            Box::new(md5()),
            Box::new(PullOnly(sha256())),
        ])),
    ]
}

// Java: DigestSinkTest#testUncommittedPublishesNothing
#[test]
fn test_uncommitted_publishes_nothing() {
    for (i, d) in shapes().iter().enumerate() {
        let mut m = Metadata::new();
        let context = ParseContext::new();
        let mut sink = d.digest_sink(&context).unwrap();
        sink.write_all(&data(5000)).unwrap();
        sink.close(&mut m, &context).unwrap();
        assert_eq!(
            None,
            m.get(MD5_KEY),
            "uncommitted sink must not publish: {i}"
        );
        assert_eq!(None, m.get(SHA_KEY));
        assert_eq!(None, m.get(&http_headers::CONTENT_LENGTH));
    }
}

// Java: DigestSinkTest#testWriteAfterCloseThrows
#[test]
fn test_write_after_close_throws() {
    for d in shapes() {
        let context = ParseContext::new();
        let mut closed = d.digest_sink(&context).unwrap();
        closed.close(&mut Metadata::new(), &context).unwrap();
        assert!(closed.write(&[1]).is_err());
        assert!(closed.write(&[0; 3]).is_err());
    }
}

/// A sink body that counts its closes and whether any published.
struct Counted {
    closes: Arc<AtomicUsize>,
    published: Arc<AtomicBool>,
    closes_itself: bool,
}

impl DigestSinkBody for Counted {
    fn write(&mut self, _buf: &[u8], control: &mut SinkControl) -> io::Result<()> {
        if self.closes_itself {
            // legal, and it makes the parent's commit() fail
            control.close();
        }
        Ok(())
    }

    fn finish(&mut self, publish: Publish<'_>) -> io::Result<()> {
        self.closes.fetch_add(1, Ordering::SeqCst);
        if publish.is_some() {
            self.published.store(true, Ordering::SeqCst);
        }
        Ok(())
    }
}

/// A digester whose sink is a [`Counted`], or that cannot make one.
struct Counting {
    closes: Arc<AtomicUsize>,
    published: Arc<AtomicBool>,
    closes_itself: bool,
    fails: bool,
}

impl Counting {
    fn new(closes: &Arc<AtomicUsize>, published: &Arc<AtomicBool>) -> Self {
        Counting {
            closes: Arc::clone(closes),
            published: Arc::clone(published),
            closes_itself: false,
            fails: false,
        }
    }
}

impl Digester for Counting {
    fn digest(
        &self,
        _tis: &mut TikaInputStream,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<()> {
        Ok(())
    }

    fn digest_sink(&self, _context: &ParseContext) -> io::Result<DigestSink<'_>> {
        if self.fails {
            return Err(io::Error::other("cannot open"));
        }
        Ok(DigestSink::new(Counted {
            closes: Arc::clone(&self.closes),
            published: Arc::clone(&self.published),
            closes_itself: self.closes_itself,
        }))
    }
}

/// A pull-only digester that throws (Java `IllegalStateException`).
struct Throwing;

impl Digester for Throwing {
    fn digest(
        &self,
        _tis: &mut TikaInputStream,
        _metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<()> {
        panic!("boom");
    }
}

// Java: DigestSinkTest#testCompositeClosesEveryChildWhenOneThrows
#[test]
fn test_composite_closes_every_child_when_one_throws() {
    let closes = Arc::new(AtomicUsize::new(0));
    let published = Arc::new(AtomicBool::new(false));
    // the thrower is pull-only, so its buffering sink throws from close()
    let d = CompositeDigester::new(vec![
        Box::new(Counting::new(&closes, &published)),
        Box::new(Throwing),
        Box::new(Counting::new(&closes, &published)),
    ]);
    let context = ParseContext::new();
    let mut sink = d.digest_sink(&context).unwrap();
    sink.write_all(&[1]).unwrap();
    // publishing is what runs the pull digester that throws
    sink.commit();
    let mut m = Metadata::new();
    assert_eq!("boom", panic_msg(|| sink.close(&mut m, &context)));
    assert_eq!(
        2,
        closes.load(Ordering::SeqCst),
        "children after the throwing one still closed"
    );
}

// Java: DigestSinkTest#testCompositeCleansUpWhenAChildSinkCannotBeCreated
// (Java also checks that no close failure was added as suppressed: Rust
// errors carry none)
#[test]
fn test_composite_cleans_up_when_a_child_sink_cannot_be_created() {
    let closes = Arc::new(AtomicUsize::new(0));
    let published = Arc::new(AtomicBool::new(false));
    let mut failing = Counting::new(&closes, &published);
    failing.fails = true;
    let d = CompositeDigester::new(vec![
        Box::new(Counting::new(&closes, &published)),
        Box::new(md5()),
        Box::new(failing),
    ]);
    let m = Metadata::new();
    let e = d.digest_sink(&ParseContext::new()).err().unwrap();
    assert_eq!(
        "cannot open",
        e.to_string(),
        "the original failure propagates"
    );
    assert_eq!(
        1,
        closes.load(Ordering::SeqCst),
        "already-created sinks are closed"
    );
    assert!(
        !published.load(Ordering::SeqCst),
        "no child may publish on the failure path"
    );
    assert_eq!(None, m.get(MD5_KEY));
    assert_eq!(None, m.get(&http_headers::CONTENT_LENGTH));
}

// Java: DigestSinkTest#testUncommittedSpillIsDeleted
#[test]
fn test_uncommitted_spill_is_deleted() {
    let _serial = counting_temp_files();
    let inner = PullOnly(md5());
    let before = temp_files();
    let mut m = Metadata::new();
    let context = ParseContext::new();
    {
        let mut sink = inner.digest_sink(&context).unwrap();
        sink.write_all(&data(MEMORY_THRESHOLD + 4096)).unwrap();
        assert_eq!(before + 1, temp_files(), "content is on disk");
        // no commit
        sink.close(&mut m, &context).unwrap();
    }
    assert_eq!(
        before,
        temp_files(),
        "an uncommitted sink still deletes its spill file"
    );
    assert_eq!(None, m.get(MD5_KEY));
}

// Java: DigestSinkTest#testCompositeClosesChildrenWhenACommitThrows
#[test]
fn test_composite_closes_children_when_a_commit_throws() {
    let _serial = counting_temp_files();
    let closes = Arc::new(AtomicUsize::new(0));
    let published = Arc::new(AtomicBool::new(false));
    let mut self_closing = Counting::new(&closes, &published);
    self_closing.closes_itself = true;
    let before = temp_files();
    let d = CompositeDigester::new(vec![Box::new(PullOnly(md5())), Box::new(self_closing)]);
    let context = ParseContext::new();
    let mut sink = d.digest_sink(&context).unwrap();
    sink.write_all(&data(MEMORY_THRESHOLD + 4096)).unwrap();
    sink.commit();
    let mut m = Metadata::new();
    assert_eq!(
        "cannot commit a closed digest sink",
        panic_msg(|| sink.close(&mut m, &context))
    );
    assert_eq!(
        before,
        temp_files(),
        "the sibling's spill file was still cleaned up"
    );
}

#[test]
fn a_dropped_sink_deletes_its_spill_and_publishes_nothing() {
    let _serial = counting_temp_files();
    let inner = PullOnly(md5());
    let before = temp_files();
    {
        let mut sink = inner.digest_sink(&ParseContext::new()).unwrap();
        sink.write_all(&data(MEMORY_THRESHOLD + 1)).unwrap();
        sink.commit();
        assert_eq!(before + 1, temp_files());
    }
    assert_eq!(before, temp_files());
}
