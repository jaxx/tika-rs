// SPDX-License-Identifier: Apache-2.0

//! The JDK's ISO-2022-KR (`sun.nio.cs.ext.ISO2022_KR`) and ISO-2022-CN
//! (`ISO2022_CN`) decoders: 7-bit, escape-designated double-byte sets
//! shifted in with SO and out with SI. The 94x94 sets are the JDK's own
//! (`iso2022_tables.txt`, from `tools/charsets/Iso2022Tables.java`).

use std::collections::HashMap;
use std::sync::LazyLock;

use super::decoder::Step;

const ESC: u8 = 0x1B;
const SO: u8 = 0x0E;
const SI: u8 = 0x0F;

const TABLES: &str = include_str!("iso2022_tables.txt");

/// A 94x94 set: the code point of row `b1`, column `b2` (both
/// `0x21`-`0x7E`) at `(b1 - 0x21) * 94 + b2 - 0x21`, or 0 if unmapped.
type Set94 = Vec<u32>;

static SETS: LazyLock<HashMap<&'static str, Set94>> = LazyLock::new(|| {
    let mut sets = HashMap::new();
    for line in TABLES.lines().filter(|l| !l.starts_with('#')) {
        let mut fields = line.split('\t');
        let name = fields.next().expect("a name");
        let set: Set94 = fields
            .map(|f| {
                if f == "-" {
                    0
                } else {
                    u32::from_str_radix(f, 16).expect("hex")
                }
            })
            .collect();
        assert_eq!(94 * 94, set.len(), "{name}");
        sets.insert(name, set);
    }
    sets
});

fn lookup(set: &str, b1: u8, b2: u8) -> Option<char> {
    if !(0x21..=0x7E).contains(&b1) || !(0x21..=0x7E).contains(&b2) {
        return None;
    }
    let cp = SETS[set][(usize::from(b1) - 0x21) * 94 + usize::from(b2) - 0x21];
    if cp == 0 { None } else { char::from_u32(cp) }
}

/// Which ISO-2022 variant, and its shift state.
#[derive(Debug, Clone)]
pub(crate) struct Iso2022 {
    cn: bool,
    shift_out: bool,
    /// the set SO shifts to, once designated
    so_set: Option<&'static str>,
}

impl Iso2022 {
    pub(crate) fn kr() -> Self {
        Self::new(false)
    }

    pub(crate) fn cn() -> Self {
        Self::new(true)
    }

    fn new(cn: bool) -> Self {
        Iso2022 {
            cn,
            shift_out: false,
            so_set: None,
        }
    }

    pub(crate) fn step(&mut self, src: &[u8]) -> Step {
        let b = src[0];
        match b {
            ESC if self.cn => self.cn_escape(src),
            ESC => {
                // ISO2022.Decoder: the one designation, or a malformed
                // `ESC x`
                if src.len() < 4 {
                    return Step::Underflow;
                }
                if &src[1..4] == b"$)C" {
                    self.so_set = Some("KSC5601");
                    Step::Char(4, None)
                } else if matches!(src[1], b'N' | b'O') {
                    // a single shift with no set to shift to
                    Step::Malformed(4)
                } else {
                    Step::Malformed(2)
                }
            }
            SO => {
                self.shift_out = true;
                Step::Char(1, None)
            }
            SI => {
                self.shift_out = false;
                Step::Char(1, None)
            }
            _ if self.shift_out => {
                if src.len() < 2 {
                    return Step::Underflow;
                }
                let set = self
                    .so_set
                    .unwrap_or(if self.cn { "GB2312" } else { "KSC5601" });
                match lookup(set, b & 0x7F, src[1] & 0x7F) {
                    Some(c) => Step::Char(2, Some(c)),
                    None => Step::Malformed(2),
                }
            }
            // a high byte outside a shift is the Latin-1 char
            _ => Step::Char(1, Some(char::from(b))),
        }
    }

    /// `ISO2022_CN.Decoder`'s escapes.
    fn cn_escape(&mut self, src: &[u8]) -> Step {
        let Some(&b2) = src.get(1) else {
            return Step::Underflow;
        };
        match b2 {
            b'$' => {
                let Some(&b3) = src.get(2) else {
                    return Step::Underflow;
                };
                if b3 == b'A' {
                    self.so_set = Some("GB2312");
                    return Step::Char(3, None);
                }
                if !matches!(b3, b')' | b'*' | b'+') {
                    return self.bad_escape(3);
                }
                let Some(&b4) = src.get(3) else {
                    return Step::Underflow;
                };
                match (b3, b4) {
                    (b')', b'A') => self.so_set = Some("GB2312"),
                    (b')', b'G') => self.so_set = Some("CNS1"),
                    // SS2 and SS3 always read CNS planes 2 and 3: the JDK
                    // designates no other plane (`ESC $ + J`..`M` are
                    // malformed)
                    (b'*', b'H') => {}
                    // the JDK's SS3 designation also resets SO to GB2312
                    (b'+', b'I') => self.so_set = Some("GB2312"),
                    _ => return self.bad_escape(4),
                }
                Step::Char(4, None)
            }
            b'N' | b'O' => {
                if src.len() < 4 {
                    return Step::Underflow;
                }
                let set = if b2 == b'N' { "CNS2" } else { "CNS3" };
                match lookup(set, src[2] & 0x7F, src[3] & 0x7F) {
                    Some(c) => Step::Char(4, Some(c)),
                    None => self.bad_escape(4),
                }
            }
            _ => self.bad_escape(2),
        }
    }

    /// A malformed escape of `n` bytes (a bad designation, or an SS2/SS3
    /// pair that does not map): the JDK's decoder also drops the SO
    /// designation back to GB2312 (the shift state stays).
    fn bad_escape(&mut self, n: usize) -> Step {
        self.so_set = None;
        Step::Malformed(n)
    }
}
