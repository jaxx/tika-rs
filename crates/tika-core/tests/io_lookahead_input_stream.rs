// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/LookaheadInputStreamTest.java`.
//! Java's `close()` is `close()` + `drop` here (the borrow of the wrapped
//! stream ends with the lookahead).

use tika_core::io::LookaheadInputStream;
use tika_core::java::io::{ByteArrayInputStream, InputStream};

fn assert_rest(stream: &mut ByteArrayInputStream, expected: &[u8]) {
    for &b in expected {
        assert_eq!(Some(b), stream.read_byte().unwrap());
    }
    assert_eq!(None, stream.read_byte().unwrap());
}

// Java: LookaheadInputStreamTest#testNullStream
#[test]
fn test_null_stream() {
    let mut lookahead = LookaheadInputStream::<ByteArrayInputStream>::new(None, 100);
    assert_eq!(None, lookahead.read_byte().unwrap());
}

// Java: LookaheadInputStreamTest#testEmptyStream
#[test]
fn test_empty_stream() {
    let mut stream = ByteArrayInputStream::new(Vec::new());
    let mut lookahead = LookaheadInputStream::new(Some(&mut stream), 100);
    assert_eq!(None, lookahead.read_byte().unwrap());
    lookahead.close().unwrap();
    drop(lookahead);
    assert_eq!(None, stream.read_byte().unwrap());
}

// Java: LookaheadInputStreamTest#testBasicLookahead
#[test]
fn test_basic_lookahead() {
    let mut stream = ByteArrayInputStream::new(&b"abc"[..]);
    let mut lookahead = LookaheadInputStream::new(Some(&mut stream), 2);
    assert_eq!(Some(b'a'), lookahead.read_byte().unwrap());
    assert_eq!(Some(b'b'), lookahead.read_byte().unwrap());
    assert_eq!(None, lookahead.read_byte().unwrap());
    lookahead.close().unwrap();
    drop(lookahead);
    assert_rest(&mut stream, b"abc");
}

// Java: LookaheadInputStreamTest#testZeroLookahead
#[test]
fn test_zero_lookahead() {
    let mut stream = ByteArrayInputStream::new(&b"abc"[..]);
    let mut lookahead = LookaheadInputStream::new(Some(&mut stream), 0);
    assert_eq!(None, lookahead.read_byte().unwrap());
    lookahead.close().unwrap();
    drop(lookahead);
    assert_rest(&mut stream, b"abc");
}

// Java: LookaheadInputStreamTest#testMarkLookahead
#[test]
fn test_mark_lookahead() {
    let mut stream = ByteArrayInputStream::new(&b"abc"[..]);
    let mut lookahead = LookaheadInputStream::new(Some(&mut stream), 2);
    lookahead.mark(1);
    assert_eq!(Some(b'a'), lookahead.read_byte().unwrap());
    lookahead.reset().unwrap();
    assert_eq!(Some(b'a'), lookahead.read_byte().unwrap());
    lookahead.mark(2);
    assert_eq!(Some(b'b'), lookahead.read_byte().unwrap());
    assert_eq!(None, lookahead.read_byte().unwrap());
    lookahead.reset().unwrap();
    assert_eq!(Some(b'b'), lookahead.read_byte().unwrap());
    assert_eq!(None, lookahead.read_byte().unwrap());
    lookahead.close().unwrap();
    drop(lookahead);
    assert_rest(&mut stream, b"abc");
}

// Java: LookaheadInputStreamTest#testSkipLookahead
#[test]
fn test_skip_lookahead() {
    let mut stream = ByteArrayInputStream::new(&b"abc"[..]);
    let mut lookahead = LookaheadInputStream::new(Some(&mut stream), 2);
    assert_eq!(1, lookahead.skip(1).unwrap());
    assert_eq!(Some(b'b'), lookahead.read_byte().unwrap());
    assert_eq!(0, lookahead.skip(1).unwrap());
    assert_eq!(None, lookahead.read_byte().unwrap());
    lookahead.close().unwrap();
    drop(lookahead);
    assert_rest(&mut stream, b"abc");
}

// ---- extra (not in Java) ----

#[test]
fn drop_rewinds_like_try_with_resources() {
    let mut stream = ByteArrayInputStream::new(&b"abc"[..]);
    {
        let mut lookahead = LookaheadInputStream::new(Some(&mut stream), 3);
        assert_eq!(b"abc", lookahead.read_n_bytes(3).unwrap().as_slice());
    }
    assert_rest(&mut stream, b"abc");
}
