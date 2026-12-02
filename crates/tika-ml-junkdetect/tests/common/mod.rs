// SPDX-License-Identifier: Apache-2.0

//! What the ported tests need of Java: `java.util.Random`,
//! `String.getBytes(charset)` (no encoders are ported) and SHA-256.

#![allow(dead_code)]

use sha2::{Digest, Sha256};
use tika_core::java::nio::charset::Charset;

/// `java.util.Random` (the 48-bit LCG).
pub struct JavaRandom(u64);

impl JavaRandom {
    const MULTIPLIER: u64 = 0x5DEECE66D;
    const MASK: u64 = (1 << 48) - 1;

    pub fn new(seed: i64) -> Self {
        JavaRandom((seed as u64 ^ Self::MULTIPLIER) & Self::MASK)
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.0 = (self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB)) & Self::MASK;
        (self.0 >> (48 - bits)) as i32
    }

    /// `nextInt(bound)`.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0);
        if bound & -bound == bound {
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let val = bits % bound;
            if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
                return val;
            }
        }
    }

    pub fn next_usize(&mut self, bound: usize) -> usize {
        self.next_int(i32::try_from(bound).unwrap()) as usize
    }

    /// `nextBytes(bytes)`.
    pub fn next_bytes(&mut self, bytes: &mut [u8]) {
        for chunk in bytes.chunks_mut(4) {
            let mut rnd = self.next(32);
            for b in chunk {
                *b = rnd as u8;
                rnd >>= 8;
            }
        }
    }

    /// `nextBoolean()`.
    pub fn next_boolean(&mut self) -> bool {
        self.next(1) != 0
    }
}

/// `s.getBytes(charset)` for the charsets the tests use; an unmappable
/// char is `?`, as in Java.
pub fn get_bytes(s: &str, charset: &str) -> Vec<u8> {
    match charset {
        "UTF-8" | "US-ASCII" => {
            if charset == "US-ASCII" {
                assert!(s.is_ascii());
            }
            s.as_bytes().to_vec()
        }
        "UTF-16LE" => s.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        "UTF-16BE" => s.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        "UTF-32LE" => s.chars().flat_map(|c| u32::from(c).to_le_bytes()).collect(),
        "UTF-32BE" => s.chars().flat_map(|c| u32::from(c).to_be_bytes()).collect(),
        "Shift_JIS" | "windows-31j" => whatwg(s, encoding_rs::SHIFT_JIS),
        "GBK" | "GB2312" => whatwg(s, encoding_rs::GBK),
        "EUC-KR" | "x-windows-949" => whatwg(s, encoding_rs::EUC_KR),
        "GB18030" => whatwg(s, encoding_rs::GB18030),
        "ISO-2022-JP" => whatwg(s, encoding_rs::ISO_2022_JP),
        single => single_byte(s, single),
    }
}

fn whatwg(s: &str, encoding: &'static encoding_rs::Encoding) -> Vec<u8> {
    let (bytes, _, unmappable) = encoding.encode(s);
    assert!(!unmappable, "{s:?} in {}", encoding.name());
    bytes.into_owned()
}

/// A single-byte charset's encoder: the inverse of its decode table
/// (the lowest byte for a char two bytes decode to).
fn single_byte(s: &str, charset: &str) -> Vec<u8> {
    let cs = Charset::for_name(charset).unwrap();
    let mut table = std::collections::HashMap::new();
    for b in (0..=255u8).rev() {
        let decoded = cs.decode(&[b]).unwrap();
        let c = decoded.chars().next().unwrap();
        if c != '\u{FFFD}' {
            table.insert(c, b);
        }
    }
    s.chars().map(|c| *table.get(&c).unwrap_or(&b'?')).collect()
}
pub fn sha256_hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// `new String(bytes, charset)`.
pub fn decode(bytes: &[u8], charset: &str) -> String {
    Charset::for_name(charset).unwrap().decode(bytes).unwrap()
}

pub fn cs(name: &str) -> Charset {
    Charset::for_name(name).unwrap()
}

/// `HashedJunkModelTest.testModel()`'s sizes and scales.
pub const LOG2: u32 = 16;

/// `HashedJunkModelTest.testModel()`: `java.util.Random` is specified, so
/// the weights are stable.
pub fn test_model() -> tika_ml_junkdetect::HashedJunkModel {
    let mut r = JavaRandom::new(5027);
    let mut pair = vec![0u8; 1 << LOG2];
    let mut point = vec![0u8; 1 << LOG2];
    r.next_bytes(&mut pair);
    r.next_bytes(&mut point);
    let signed = |v: Vec<u8>| v.into_iter().map(|b| b as i8).collect::<Vec<_>>();
    let script = |n| tika_core::java::lang::UnicodeScript::value_of(n).unwrap();
    tika_ml_junkdetect::HashedJunkModel::create(
        LOG2,
        3,
        0.01,
        &signed(pair),
        1.0,
        0.02,
        -0.5,
        &signed(point),
        [script("LATIN"), script("GREEK")],
    )
    .unwrap()
}

/// The module's test classpath: tika-core's detectors, Mojibuster and the
/// junk filter, as `new DefaultEncodingDetector()` finds them.
pub fn default_detector() -> tika_core::detect::DefaultEncodingDetector {
    let mut detectors = tika_core::detect::tika_core_encoding_detectors();
    detectors.extend(tika_encoding_detector_mojibuster::encoding_detectors());
    detectors.extend(tika_ml_junkdetect::encoding_detectors());
    tika_core::detect::DefaultEncodingDetector::with_detectors(detectors, &[])
}

/// `new DefaultEncodingDetector().detect(TikaInputStream.get(bytes), ...)`.
pub fn detect_default(bytes: &[u8]) -> Vec<tika_core::detect::EncodingResult> {
    use tika_core::detect::EncodingDetector;
    let mut tis = tika_core::io::TikaInputStream::from_bytes(bytes.to_vec());
    default_detector()
        .detect(
            Some(&mut tis),
            &mut tika_core::metadata::Metadata::new(),
            &mut tika_core::parser::ParseContext::new(),
        )
        .unwrap()
}

/// `contextWith(results...)`: one stub detector's results in an
/// `EncodingDetectorContext`, shared through a `ParseContext`.
pub fn context_with(
    results: Vec<tika_core::detect::EncodingResult>,
) -> (
    std::sync::Arc<tika_core::detect::SharedEncodingDetectorContext>,
    tika_core::parser::ParseContext,
) {
    let mut ctx = tika_core::detect::EncodingDetectorContext::new();
    ctx.add_result(results, "stub");
    let shared = std::sync::Arc::new(std::sync::Mutex::new(ctx));
    let mut pc = tika_core::parser::ParseContext::new();
    pc.set_arc(Some(std::sync::Arc::clone(&shared)));
    (shared, pc)
}

/// `new EncodingResult(cs, conf, label, type)` with the charset's name.
pub fn er(
    name: &str,
    conf: f32,
    ty: tika_core::detect::ResultType,
) -> tika_core::detect::EncodingResult {
    let c = cs(name);
    tika_core::detect::EncodingResult::with_type(c, conf, Some(c.name()), ty)
}

/// The bundled model.
pub fn bundled() -> std::sync::Arc<tika_ml_junkdetect::HashedJunkModel> {
    std::sync::Arc::clone(
        tika_ml_junkdetect::JunkDetector::load_from_classpath()
            .unwrap()
            .get_model(),
    )
}

pub fn unhex(h: &str) -> Vec<u8> {
    (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}
