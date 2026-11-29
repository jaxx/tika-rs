// SPDX-License-Identifier: Apache-2.0

//! Port of `charsetdetector.charsets`: the two WHATWG charsets the JDK
//! lacks. Both are [`Charset::custom`] charsets of tika-core, which also
//! has their decoders; neither can encode (Java throws).

use tika_core::java::nio::charset::Charset;

/// `new ReplacementCharset()`: `replacement`, whose decoder turns all its
/// input into one U+FFFD (it mitigates wrong-charset attacks).
pub fn replacement_charset() -> Charset {
    Charset::custom("replacement").expect("tika-core defines it")
}

/// `new XUserDefinedCharset()`: `x-user-defined`, ASCII plus byte `b`
/// from 0x80 up as U+F700 + `b`.
pub fn x_user_defined_charset() -> Charset {
    Charset::custom("x-user-defined").expect("tika-core defines it")
}
