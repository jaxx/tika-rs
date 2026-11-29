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
        "EUC-KR" => whatwg(s, encoding_rs::EUC_KR),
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
        .map(|x| format!("{x:02X}"))
        .collect()
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

pub fn unhex(h: &str) -> Vec<u8> {
    (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

pub fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

/// `EvidenceProbeTest.ascii(n, seed)`: header-like ASCII lines.
pub fn ascii(n: usize, seed: i64) -> Vec<u8> {
    const WORDS: [&str; 18] = [
        "Received:",
        "from",
        "mail",
        "server",
        "by",
        "relay",
        "with",
        "ESMTP",
        "id",
        "for",
        "Tue,",
        "Nov",
        "2026",
        "Subject:",
        "report",
        "status",
        "the",
        "and",
    ];
    let mut r = JavaRandom::new(seed);
    let mut sb = String::new();
    while sb.len() < n {
        sb.push_str(WORDS[r.next_usize(WORDS.len())]);
        sb.push_str(if r.next_int(8) == 0 { "\r\n" } else { " " });
    }
    sb.truncate(n);
    sb.into_bytes()
}

pub const RUSSIAN: &str = "Съешь же ещё этих мягких французских булок, да выпей чаю. ";
pub const JAPANESE: &str = "日本語のテスト文章です。これは七ビットの文書です。";
pub const HEBREW: &str = "שלום עולם זהו מסמך בעברית על המחשב והספרים של המדינה היום. ";
pub const ARABIC: &str = "مرحبا بالعالم هذا نص عربي عن الحاسوب والكتب في المدينة اليوم. ";
pub const LATIN: &str = "\nPage 12 of 345 - Report ABC 2024 - Ref 9876\n";

/// `windowsStartOnDbcsCharacterBoundaries`' Japanese text for `split`.
pub fn dbcs_text(split: i64) -> String {
    let chars: Vec<char> = "表ソ能予あい日本".chars().collect();
    let mut r = JavaRandom::new(split);
    let mut sb = String::new();
    while sb.encode_utf16().count() < 600 {
        let k = 1 + r.next_int(6);
        for _ in 0..k {
            sb.push(chars[r.next_usize(chars.len())]);
            if r.next_int(3) == 0 {
                sb.push('a');
            }
        }
        sb.push_str(if r.next_int(4) == 0 { SPACES_40 } else { "  " });
    }
    sb
}

/// The HZ run of `hzRunIsWindowedWhole`: GB2312 with the high bits
/// cleared, between `~{` and `~}`.
pub fn hz_run() -> Vec<u8> {
    let gb = get_bytes(&"中文测试文本".repeat(40), "GB2312");
    let mut hz = b"~{".to_vec();
    hz.extend(gb.iter().map(|x| x & 0x7F));
    hz.extend_from_slice(b"~}");
    hz
}

const SPACES_40: &str = "                                        ";
