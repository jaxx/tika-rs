// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/EndianUtilsTest.java`.

use tika_core::error::TikaError;
use tika_core::io::endian_utils;
use tika_core::java::io::ByteArrayInputStream;

fn s(data: &[u8]) -> ByteArrayInputStream {
    ByteArrayInputStream::new(data)
}

// Java: EndianUtilsTest#testReadUE7
#[test]
fn test_read_ue7() {
    assert_eq!(8, endian_utils::read_ue7(&mut s(&[0x08])).unwrap());
    assert_eq!(542, endian_utils::read_ue7(&mut s(&[0x84, 0x1e])).unwrap());
    assert_eq!(
        728855,
        endian_utils::read_ue7(&mut s(&[0xac, 0xbe, 0x17])).unwrap()
    );
}

// Java: EndianUtilsTest#testReadUIntLE
#[test]
fn test_read_uint_le() {
    assert_eq!(
        8,
        endian_utils::read_uint_le(&mut s(&[0x08, 0, 0, 0])).unwrap()
    );
    assert_eq!(
        4294967280,
        endian_utils::read_uint_le(&mut s(&[0xF0, 0xFF, 0xFF, 0xFF])).unwrap()
    );
    assert!(matches!(
        endian_utils::read_uint_le(&mut s(&[0xFF, 0xFF, 0xFF])),
        Err(TikaError::BufferUnderrun)
    ));
}

// Java: EndianUtilsTest#testReadUIntBE
#[test]
fn test_read_uint_be() {
    assert_eq!(
        8,
        endian_utils::read_uint_be(&mut s(&[0, 0, 0, 0x08])).unwrap()
    );
    assert_eq!(
        4294967280,
        endian_utils::read_uint_be(&mut s(&[0xFF, 0xFF, 0xFF, 0xF0])).unwrap()
    );
    // (Java calls readUIntLE here too)
    assert!(matches!(
        endian_utils::read_uint_le(&mut s(&[0xFF, 0xFF, 0xFF])),
        Err(TikaError::BufferUnderrun)
    ));
}

// Java: EndianUtilsTest#testReadIntME
#[test]
fn test_read_int_me() {
    assert_eq!(
        0x0a0b0c0d,
        endian_utils::read_int_me(&mut s(&[0x0b, 0x0a, 0x0d, 0x0c])).unwrap()
    );
    assert_eq!(
        0xfffefdfc_u32 as i32,
        endian_utils::read_int_me(&mut s(&[0xFE, 0xFF, 0xFC, 0xFD])).unwrap()
    );
    assert!(matches!(
        endian_utils::read_int_me(&mut s(&[0xFF, 0xFF, 0xFF])),
        Err(TikaError::BufferUnderrun)
    ));
}

// ---- extra (not in Java) ----

#[test]
fn ue7_uses_at_most_six_bytes() {
    // seven continuation bytes: Java reads the 7th, drops it, returns 6 groups
    let mut st = s(&[0x81, 0x81, 0x81, 0x81, 0x81, 0x81, 0x81, 0x05]);
    // six 7-bit groups of 1: sum of 128^k for k in 0..6
    assert_eq!(34_630_287_489, endian_utils::read_ue7(&mut st).unwrap());
    assert_eq!(7, st.position());
    let err = endian_utils::read_ue7(&mut s(&[0x81])).unwrap_err();
    assert_eq!("Buffer underun; expected one more byte", err.to_string());
}

#[test]
fn slice_getters_and_signed_reads() {
    let d = [0xFE, 0xFF, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];
    assert_eq!(-2, endian_utils::get_short_le(&d, 0));
    assert_eq!(0xFFFE, endian_utils::get_ushort_le(&d, 0));
    assert_eq!(0xFEFF, endian_utils::get_ushort_be(&d, 0));
    assert_eq!(0x0403_0201, endian_utils::get_int_le(&d, 2));
    assert_eq!(0x0807_0605_0403_0201, endian_utils::get_long_le(&d, 2));
    assert_eq!(0xFE, endian_utils::get_ubyte(&d, 0));
    assert_eq!(-2, endian_utils::read_short_le(&mut s(&d)).unwrap());
    assert_eq!(
        0xFEFF_0102_0304_0506_u64 as i64,
        endian_utils::read_long_be(&mut s(&d)).unwrap()
    );
    assert_eq!(
        "org.apache.tika.io.EndianUtils$BufferUnderrunException",
        TikaError::buffer_underrun().java_class_name()
    );
    assert!(TikaError::buffer_underrun().is_tika_exception());
}
