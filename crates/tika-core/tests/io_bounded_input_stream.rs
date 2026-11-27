// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/BoundedInputStreamTest.java`.

use std::io::{self, Read};

use tika_core::io::BoundedInputStream;
use tika_core::java::io::{ByteArrayInputStream, InputStream};

/// Java's anonymous `ByteArrayInputStream` whose `skip` claims success.
struct Lying(ByteArrayInputStream);
impl Read for Lying {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}
impl InputStream for Lying {
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        Ok(n) // like a FileInputStream past EOF
    }
}

// Java: BoundedInputStreamTest#skipReadsAndStaysWithinTheBound
#[test]
fn skip_reads_and_stays_within_the_bound() {
    let data = b"0123456789";
    let mut bis = BoundedInputStream::new(5, Lying(ByteArrayInputStream::new(&data[..])));
    assert_eq!(3, bis.skip(3).unwrap());
    assert_eq!(Some(b'3'), bis.read_byte().unwrap());
    // bounded: only one byte remains under the limit
    assert_eq!(1, bis.skip(100).unwrap());
    assert_eq!(None, bis.read_byte().unwrap());

    let mut bis = BoundedInputStream::new(8, ByteArrayInputStream::new(&data[..]));
    bis.read_byte().unwrap();
    bis.mark(10);
    bis.read_byte().unwrap();
    bis.read_byte().unwrap();
    bis.reset().unwrap();
    // reset returns to the marked position
    assert_eq!(Some(b'1'), bis.read_byte().unwrap());
    // and the bound counts from the mark, not from zero
    assert_eq!(6, bis.skip(100).unwrap());
}

// Java: BoundedInputStreamTest#readNBytesHonorsTheBound
#[test]
fn read_n_bytes_honors_the_bound() {
    let data = b"0123456789";
    let mut bis = BoundedInputStream::new(5, ByteArrayInputStream::new(&data[..]));
    assert_eq!(b"01234", bis.read_n_bytes(100).unwrap().as_slice());
    assert_eq!(None, bis.read_byte().unwrap());

    let mut bis = BoundedInputStream::new(5, ByteArrayInputStream::new(&data[..]));
    let mut buf = [0u8; 10];
    assert_eq!(5, bis.read_n_bytes_into(&mut buf[0..10]).unwrap());
    assert_eq!(0, bis.read_n_bytes_into(&mut buf[5..10]).unwrap());
    assert_eq!(b"01234", &buf[..5]);
}

// ---- extra (not in Java) ----

#[test]
fn position_advances_on_eof_read_like_java() {
    let mut bis = BoundedInputStream::new(-1, ByteArrayInputStream::new(&b"a"[..]));
    assert_eq!(Some(b'a'), bis.read_byte().unwrap());
    assert_eq!(None, bis.read_byte().unwrap());
    assert_eq!(2, bis.pos());
    assert!(bis.has_hit_bound()); // unbounded: always true, as in Java
}
