// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/TailStreamTest.java`.

use std::io::Read;

use tika_core::io::TailStream;
use tika_core::java::io::{ByteArrayInputStream, InputStream};

const TEXT: &str = concat!(
    "Lorem ipsum dolor sit amet, consetetur ",
    "sadipscing elitr, sed diam nonumy eirmod tempor invidunt ut ",
    "labore et dolore magna aliquyam erat, sed diam voluptua. At vero",
    " eos et accusam et justo duo dolores et ea rebum. Stet clita ",
    "kasd gubergren, no sea takimata sanctus est Lorem ipsum dolor ",
    "sit amet."
);

fn generate_text(from: usize, length: usize) -> String {
    let count = from + length;
    let mut buf = String::with_capacity(count);
    while buf.len() < count {
        buf.push_str(TEXT);
    }
    buf[from..from + length].to_string()
}

fn generate_stream(from: usize, length: usize) -> ByteArrayInputStream {
    ByteArrayInputStream::new(generate_text(from, length).into_bytes())
}

/// Byte-by-byte, like Java's `readStream`.
fn read_stream<S: InputStream>(s: &mut S) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(c) = s.read_byte().unwrap() {
        out.push(c);
    }
    out
}

fn tail_str<S: InputStream>(s: &TailStream<S>) -> String {
    String::from_utf8(s.tail()).unwrap()
}

// Java: TailStreamTest#testTailBeforeRead
#[test]
fn test_tail_before_read() {
    let mut stream = TailStream::new(generate_stream(0, 100), 50);
    assert_eq!(0, stream.tail().len());
    stream.close().unwrap();
}

// Java: TailStreamTest#testTailBufferPartlyRead
#[test]
fn test_tail_buffer_partly_read() {
    let count = 64;
    let mut stream = TailStream::new(generate_stream(0, count), 2 * count);
    let data = read_stream(&mut stream);
    assert_eq!(data, stream.tail());
}

// Java: TailStreamTest#testTailSingleByteReads
#[test]
fn test_tail_single_byte_reads() {
    let count = 128;
    let mut stream = TailStream::new(generate_stream(0, 2 * count), count);
    read_stream(&mut stream);
    assert_eq!(generate_text(count, count), tail_str(&stream));
}

// Java: TailStreamTest#testTailChunkReads
#[test]
fn test_tail_chunk_reads() {
    let (count, tail_size, buf_size) = (16384, 61, 100);
    let mut stream = TailStream::new(generate_stream(0, count), tail_size);
    let mut buf = vec![0u8; buf_size];
    let read = stream.read(&mut buf[10..18]).unwrap();
    assert_eq!(8, read);
    while stream.read(&mut buf).unwrap() != 0 {}
    assert_eq!(
        generate_text(count - tail_size, tail_size),
        tail_str(&stream)
    );
}

// Java: TailStreamTest#testReadWithMarkAndReset
#[test]
fn test_read_with_mark_and_reset() {
    let tail_size = 64;
    let mut stream = TailStream::new(generate_stream(0, 2 * tail_size), tail_size);
    let mut buf = vec![0u8; tail_size / 2];
    assert_eq!(tail_size / 2, stream.read(&mut buf).unwrap());
    stream.mark(tail_size);
    assert_eq!(tail_size / 2, stream.read(&mut buf).unwrap());
    stream.reset().unwrap();
    read_stream(&mut stream);
    assert_eq!(generate_text(tail_size, tail_size), tail_str(&stream));
}

// Java: TailStreamTest#testResetWithoutMark
#[test]
fn test_reset_without_mark() {
    let (tail_size, count) = (75, 128);
    let mut stream = TailStream::new(generate_stream(0, count), tail_size);
    stream.reset().unwrap();
    let mut buf = vec![0u8; count];
    assert_eq!(count, stream.read(&mut buf).unwrap());
    assert_eq!(
        generate_text(count - tail_size, tail_size),
        tail_str(&stream)
    );
}

// Java: TailStreamTest#testSkip
#[test]
fn test_skip() {
    let (tail_size, count, skip_count) = (128, 1024, 512);
    let mut stream = TailStream::new(generate_stream(0, count), tail_size);
    assert_eq!(skip_count as i64, stream.skip(skip_count as i64).unwrap());
    assert_eq!(
        generate_text(skip_count - tail_size, tail_size),
        tail_str(&stream)
    );
}

// Java: TailStreamTest#testSkipEOS
#[test]
fn test_skip_eos() {
    let count = 128;
    let mut stream = TailStream::new(generate_stream(0, count), 2 * count);
    assert_eq!(count as i64, stream.skip(2 * count as i64).unwrap());
    assert_eq!(generate_text(0, count), tail_str(&stream));
}

// Java: TailStreamTest#testSkipReadEnd
#[test]
fn test_skip_read_end() {
    let count = 128;
    let mut stream = TailStream::new(generate_stream(0, count), 2 * count);
    read_stream(&mut stream);
    assert_eq!(-1, stream.skip(1).unwrap());
}
