// SPDX-License-Identifier: Apache-2.0

//! `Charset.newDecoder()`: bytes to text as the JDK 21 decoders give them.
//!
//! - UTF-8, UTF-16 and UTF-32 (with their BOM variants) are the JDK's
//!   `sun.nio.cs` decoders, port for port, so malformed input becomes the
//!   same U+FFFD runs (`UTF_8`, `UnicodeDecoder`, `UTF_32Coder`);
//! - every single-byte charset decodes through the JDK's own table
//!   (`single_byte.txt`, from `tools/charsets/SingleByte.java`);
//! - the multi-byte CJK charsets decode with `encoding_rs`, the WHATWG
//!   decoders, which differ from the JDK's in vendor extensions and in
//!   how many bytes a malformed sequence takes; the two browser-patched
//!   charsets of `CharsetSupersets` are exactly those WHATWG decoders.
//!
//! A charset none of these covers (the IBM double-byte EBCDIC ones,
//! x-euc-tw, ...) has no decoder.
//!
//! Java chars are UTF-16 units; text here is a `String`, so a lone
//! surrogate (which only UTF-32 can produce, from a surrogate code point)
//! becomes U+FFFD.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::charset::Charset;

const REPLACEMENT: char = '\u{FFFD}';

/// The JDK's single-byte decode tables: a name, then 256 UTF-16 units.
const SINGLE_BYTE: &str = include_str!("single_byte.txt");

static SINGLE_BYTE_TABLES: LazyLock<HashMap<&'static str, [u16; 256]>> = LazyLock::new(|| {
    let mut tables = HashMap::new();
    for line in SINGLE_BYTE.lines().filter(|l| !l.starts_with('#')) {
        let mut fields = line.split('\t');
        let name = fields.next().expect("a name");
        let mut table = [0u16; 256];
        for (slot, hex) in table.iter_mut().zip(fields) {
            *slot = u16::from_str_radix(hex, 16).expect("hex");
        }
        tables.insert(name, table);
    }
    tables
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteOrder {
    None,
    Big,
    Little,
}

/// One decoding step's outcome.
pub(crate) enum Step {
    /// `n` bytes consumed, giving `c` (if any: a BOM gives none).
    Char(usize, Option<char>),
    Malformed(usize),
    /// more input is needed
    Underflow,
}

enum Kind {
    Utf8,
    /// `UnicodeDecoder`
    Utf16 {
        current: ByteOrder,
        default: ByteOrder,
    },
    /// `UTF_32Coder.Decoder`
    Utf32 {
        expected: ByteOrder,
        current: ByteOrder,
    },
    Single(&'static [u16; 256]),
    /// WHATWG `replacement` (`ReplacementCharset`): one U+FFFD for all the
    /// input, whatever it is
    Replacement {
        replaced: bool,
    },
    /// WHATWG `x-user-defined` (`XUserDefinedCharset`): ASCII, and byte `b`
    /// from 0x80 up as U+F700 + b
    XUserDefined,
    /// `ISO2022_KR` and `ISO2022_CN`
    Iso2022(super::iso2022::Iso2022),
    Whatwg(Box<encoding_rs::Decoder>),
}

/// Malformed or unmappable input, in a [`CharsetDecoder::decode_strict`]
/// run (Java: `CodingErrorAction.REPORT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MalformedInput;

/// A `CharsetDecoder`: stateful, fed in chunks. Bad input is replaced
/// with U+FFFD (Java's `InputStreamReader`/`new String` behaviour) or,
/// in [`decode_strict`](Self::decode_strict), reported.
pub struct CharsetDecoder {
    charset: Charset,
    kind: Kind,
    /// an incomplete sequence held for the next chunk
    pending: Vec<u8>,
    /// `replaceWith(...)`; `None` is the default U+FFFD
    replacement: Option<String>,
}

impl std::fmt::Debug for CharsetDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CharsetDecoder")
            .field("charset", &self.charset)
            .finish_non_exhaustive()
    }
}

/// The `encoding_rs` decoder for a multi-byte charset.
fn whatwg(name: &str) -> Option<&'static encoding_rs::Encoding> {
    use encoding_rs::*;
    Some(match name {
        "Shift_JIS" | "windows-31j" => SHIFT_JIS,
        "EUC-JP" | "x-eucJP-Open" | "x-eucJP-Open-WHATWG" => EUC_JP,
        "ISO-2022-JP"
        | "ISO-2022-JP-2"
        | "x-windows-50220"
        | "x-windows-50221"
        | "x-windows-iso2022jp" => ISO_2022_JP,
        "EUC-KR" | "x-windows-949" => EUC_KR,
        "GBK" | "GB2312" | "x-mswin-936" => GBK,
        "GB18030" => GB18030,
        "Big5"
        | "Big5-HKSCS"
        | "x-windows-950"
        | "x-MS950-HKSCS"
        | "x-MS950-HKSCS-XP"
        | "x-Big5-HKSCS-2001"
        | "x-Big5-HKSCS-WHATWG" => BIG5,
        _ => return None,
    })
}

impl CharsetDecoder {
    /// `charset.newDecoder()`, or `None` when no decoder is ported for it.
    pub fn new(charset: Charset) -> Option<CharsetDecoder> {
        use ByteOrder::*;
        let kind = match charset.name() {
            "UTF-8" => Kind::Utf8,
            "UTF-16" => Kind::Utf16 {
                current: None,
                default: Big,
            },
            // x-UTF-16LE-BOM reads a BOM, little-endian without one
            "x-UTF-16LE-BOM" => Kind::Utf16 {
                current: None,
                default: Little,
            },
            "UTF-16BE" => Kind::Utf16 {
                current: Big,
                default: Big,
            },
            "UTF-16LE" => Kind::Utf16 {
                current: Little,
                default: Big,
            },
            "UTF-32" => Kind::Utf32 {
                expected: None,
                current: None,
            },
            "UTF-32BE" | "X-UTF-32BE-BOM" => Kind::Utf32 {
                expected: Big,
                current: None,
            },
            "UTF-32LE" | "X-UTF-32LE-BOM" => Kind::Utf32 {
                expected: Little,
                current: None,
            },
            "replacement" if !charset.is_jdk() => Kind::Replacement { replaced: false },
            "x-user-defined" if !charset.is_jdk() => Kind::XUserDefined,
            "ISO-2022-KR" => Kind::Iso2022(super::iso2022::Iso2022::kr()),
            "ISO-2022-CN" => Kind::Iso2022(super::iso2022::Iso2022::cn()),
            name => match SINGLE_BYTE_TABLES.get(name) {
                Some(table) => Kind::Single(table),
                Option::None => {
                    Kind::Whatwg(Box::new(whatwg(name)?.new_decoder_without_bom_handling()))
                }
            },
        };
        Some(CharsetDecoder {
            charset,
            kind,
            pending: Vec::new(),
            replacement: Option::None,
        })
    }

    /// `charset()`.
    pub fn charset(&self) -> Charset {
        self.charset
    }

    /// `replaceWith(replacement)`: what bad input becomes when it is
    /// replaced (Java's default is U+FFFD).
    pub fn replace_with(mut self, replacement: &str) -> Self {
        self.replacement = Some(replacement.to_string());
        self
    }

    fn push_replacement(replacement: Option<&str>, out: &mut String) {
        match replacement {
            Some(r) => out.push_str(r),
            None => out.push(REPLACEMENT),
        }
    }

    /// `decode(in, out, endOfInput)` with bad input replaced: appends the
    /// text of `input` to `out`. An incomplete sequence at the end is kept
    /// for the next call, or replaced when `end_of_input`.
    pub fn decode(&mut self, input: &[u8], end_of_input: bool, out: &mut String) {
        let _ = self.run(input, end_of_input, out, false);
    }

    /// As [`decode`](Self::decode), but stopping at the first malformed
    /// or unmappable sequence (Java: `CodingErrorAction.REPORT`).
    pub fn decode_strict(
        &mut self,
        input: &[u8],
        end_of_input: bool,
        out: &mut String,
    ) -> Result<(), MalformedInput> {
        self.run(input, end_of_input, out, true)
    }

    fn run(
        &mut self,
        input: &[u8],
        end_of_input: bool,
        out: &mut String,
        strict: bool,
    ) -> Result<(), MalformedInput> {
        let replacement = self.replacement.clone();
        if let Kind::Whatwg(decoder) = &mut self.kind {
            return whatwg_run(
                decoder,
                input,
                end_of_input,
                out,
                strict,
                replacement.as_deref(),
            );
        }
        if let Kind::Replacement { replaced } = &mut self.kind {
            // malformedForLength(remaining) once, then everything is consumed
            if !input.is_empty() && !*replaced {
                *replaced = true;
                if strict {
                    return Err(MalformedInput);
                }
                Self::push_replacement(replacement.as_deref(), out);
            }
            return Ok(());
        }
        let mut buf = std::mem::take(&mut self.pending);
        buf.extend_from_slice(input);
        let mut sp = 0;
        while sp < buf.len() {
            match self.step(&buf[sp..]) {
                Step::Char(n, c) => {
                    if let Some(c) = c {
                        out.push(c);
                    }
                    sp += n;
                }
                Step::Malformed(n) => {
                    if strict {
                        return Err(MalformedInput);
                    }
                    Self::push_replacement(replacement.as_deref(), out);
                    sp += n;
                }
                Step::Underflow => break,
            }
        }
        if sp < buf.len() {
            if end_of_input {
                // CharsetDecoder.decode: what is left at the end is one
                // malformed sequence
                if strict {
                    return Err(MalformedInput);
                }
                Self::push_replacement(replacement.as_deref(), out);
            } else {
                self.pending = buf[sp..].to_vec();
            }
        }
        Ok(())
    }

    fn step(&mut self, src: &[u8]) -> Step {
        match &mut self.kind {
            Kind::Utf8 => utf8_step(src),
            Kind::Utf16 {
                current, default, ..
            } => utf16_step(src, current, *default),
            Kind::Utf32 { expected, current } => utf32_step(src, *expected, current),
            Kind::Single(table) => {
                let u = table[usize::from(src[0])];
                if u == 0xFFFD {
                    // unmappableForLength(1)
                    Step::Malformed(1)
                } else {
                    Step::Char(1, Some(char::from_u32(u32::from(u)).unwrap_or(REPLACEMENT)))
                }
            }
            Kind::XUserDefined => {
                let b = src[0];
                let c = if b < 0x80 {
                    char::from(b)
                } else {
                    // U+F780..U+F7FF: private use, always a char
                    char::from_u32(0xF700 + u32::from(b)).unwrap_or(REPLACEMENT)
                };
                Step::Char(1, Some(c))
            }
            Kind::Iso2022(state) => state.step(src),
            Kind::Whatwg(_) | Kind::Replacement { .. } => unreachable!("decoded in run"),
        }
    }

    /// `reset()`, then `decode(ByteBuffer.wrap(window), CharBuffer.allocate(1),
    /// true)` with `CodingErrorAction.REPORT`: how many bytes the first char
    /// takes, or the error. Most of Java's decoders look at the next char
    /// before they find the one-char buffer full, so a malformed or
    /// incomplete second char in the window is an error too; the
    /// `DoubleByte` ones (`Shift_JIS`, `windows-31j`, `EUC-KR`, `GBK`, ...)
    /// stop at the full buffer first. A first char that needs two UTF-16
    /// units does not fit, and nothing is consumed for it.
    pub fn decode_first_char(&mut self, window: &[u8]) -> Result<usize, MalformedInput> {
        self.reset();
        if let Kind::Whatwg(decoder) = &self.kind {
            // encoding_rs keeps room for two units, so the first char's
            // end is found from growing prefixes (the WHATWG multi-byte
            // decoders carry no state from one char to the next)
            let encoding = decoder.encoding();
            let next_char_checked = !DOUBLE_BYTE.contains(&self.charset.name());
            let run = |bytes: &[u8], last: bool| {
                let mut d = encoding.new_decoder_without_bom_handling();
                let mut out = [0u16; 8];
                let (result, _, written) =
                    d.decode_to_utf16_without_replacement(bytes, &mut out, last);
                (
                    matches!(result, encoding_rs::DecoderResult::Malformed(..)),
                    written,
                )
            };
            for k in 1..=window.len() {
                match run(&window[..k], false) {
                    (true, _) => return Err(MalformedInput),
                    (false, 0) => {}
                    (false, 1) => {
                        if !next_char_checked {
                            return Ok(k);
                        }
                        return match run(&window[k..], true) {
                            (true, 0) => Err(MalformedInput),
                            _ => Ok(k),
                        };
                    }
                    // a surrogate pair, or a sequence giving two chars:
                    // no room in the one-char buffer
                    (false, _) => return Ok(0),
                }
            }
            // what is left at the end of input is malformed
            return if window.is_empty() {
                Ok(0)
            } else {
                Err(MalformedInput)
            };
        }
        if let Kind::Replacement { .. } = self.kind {
            return if window.is_empty() {
                Ok(0)
            } else {
                Err(MalformedInput)
            };
        }
        let mut consumed = 0;
        loop {
            if consumed == window.len() {
                return Ok(consumed);
            }
            match self.step(&window[consumed..]) {
                // a BOM: consumed, no char
                Step::Char(n, None) => consumed += n,
                Step::Char(n, Some(c)) => {
                    if c.len_utf16() == 2 {
                        return Ok(consumed);
                    }
                    consumed += n;
                    break;
                }
                // what is left at the end of input is malformed
                Step::Malformed(_) | Step::Underflow => return Err(MalformedInput),
            }
        }
        if consumed == window.len() {
            return Ok(consumed);
        }
        match self.step(&window[consumed..]) {
            Step::Malformed(_) | Step::Underflow => Err(MalformedInput),
            Step::Char(..) => Ok(consumed),
        }
    }

    /// `reset()`: back to the initial state.
    pub fn reset(&mut self) {
        if let Some(d) = CharsetDecoder::new(self.charset) {
            *self = d;
        }
    }
}

/// The JDK charsets whose decoders are `sun.nio.cs.DoubleByte.Decoder`s:
/// their loop stops when the output is full before it reads the next
/// char.
const DOUBLE_BYTE: &[&str] = &[
    "Shift_JIS",
    "windows-31j",
    "EUC-KR",
    "x-windows-949",
    "GBK",
    "x-mswin-936",
    "GB2312",
    "Big5",
    "Big5-HKSCS",
    "x-windows-950",
];

fn whatwg_run(
    decoder: &mut encoding_rs::Decoder,
    input: &[u8],
    end_of_input: bool,
    out: &mut String,
    strict: bool,
    replacement: Option<&str>,
) -> Result<(), MalformedInput> {
    let mut src = input;
    loop {
        let need = decoder
            .max_utf8_buffer_length(src.len())
            .unwrap_or(src.len() * 3 + 16);
        out.reserve(need);
        if strict || replacement.is_some() {
            let (result, read) =
                decoder.decode_to_string_without_replacement(src, out, end_of_input);
            src = &src[read..];
            match (result, replacement) {
                (encoding_rs::DecoderResult::InputEmpty, _) => return Ok(()),
                (encoding_rs::DecoderResult::OutputFull, _) => continue,
                (encoding_rs::DecoderResult::Malformed(..), Some(r)) if !strict => {
                    out.push_str(r);
                    continue;
                }
                (encoding_rs::DecoderResult::Malformed(..), _) => return Err(MalformedInput),
            }
        }
        let (result, read, _) = decoder.decode_to_string(src, out, end_of_input);
        src = &src[read..];
        if result == encoding_rs::CoderResult::InputEmpty {
            return Ok(());
        }
    }
}

fn is_cont(b: u8) -> bool {
    b & 0xc0 == 0x80
}

/// `UTF_8.Decoder.malformedN` for a 3- or 4-byte lead.
fn utf8_malformed_n(src: &[u8], nb: usize) -> usize {
    let (b1, b2) = (src[0], src[1]);
    match nb {
        3 => {
            if (b1 == 0xe0 && b2 & 0xe0 == 0x80) || !is_cont(b2) {
                1
            } else {
                2
            }
        }
        _ => {
            if b1 > 0xf4
                || (b1 == 0xf0 && !(0x90..=0xbf).contains(&b2))
                || (b1 == 0xf4 && b2 & 0xf0 != 0x80)
                || !is_cont(b2)
            {
                1
            } else if !is_cont(src[2]) {
                2
            } else {
                3
            }
        }
    }
}

/// One step of `UTF_8.Decoder.decodeArrayLoop`.
fn utf8_step(src: &[u8]) -> Step {
    let b1 = src[0];
    let rem = src.len();
    if b1 < 0x80 {
        Step::Char(1, Some(char::from(b1)))
    } else if b1 >> 5 == 0b110 && b1 & 0x1e != 0 {
        if rem < 2 {
            return Step::Underflow;
        }
        let b2 = src[1];
        if !is_cont(b2) {
            return Step::Malformed(1);
        }
        let c = (u32::from(b1 & 0x1f) << 6) | u32::from(b2 & 0x3f);
        Step::Char(2, char::from_u32(c))
    } else if b1 >> 4 == 0b1110 {
        if rem < 3 {
            // isMalformed3_2
            if rem > 1 && ((b1 == 0xe0 && src[1] & 0xe0 == 0x80) || !is_cont(src[1])) {
                return Step::Malformed(1);
            }
            return Step::Underflow;
        }
        let (b2, b3) = (src[1], src[2]);
        if (b1 == 0xe0 && b2 & 0xe0 == 0x80) || !is_cont(b2) || !is_cont(b3) {
            return Step::Malformed(utf8_malformed_n(src, 3));
        }
        let c = (u32::from(b1 & 0x0f) << 12) | (u32::from(b2 & 0x3f) << 6) | u32::from(b3 & 0x3f);
        match char::from_u32(c) {
            Some(c) => Step::Char(3, Some(c)),
            // a surrogate
            None => Step::Malformed(3),
        }
    } else if b1 >> 3 == 0b11110 {
        if rem < 4 {
            if b1 > 0xf4
                || (rem > 1
                    && ((b1 == 0xf0 && !(0x90..=0xbf).contains(&src[1]))
                        || (b1 == 0xf4 && src[1] & 0xf0 != 0x80)
                        || !is_cont(src[1])))
            {
                return Step::Malformed(1);
            }
            if rem > 2 && !is_cont(src[2]) {
                return Step::Malformed(2);
            }
            return Step::Underflow;
        }
        let (b2, b3, b4) = (src[1], src[2], src[3]);
        let uc = (u32::from(b1 & 0x07) << 18)
            | (u32::from(b2 & 0x3f) << 12)
            | (u32::from(b3 & 0x3f) << 6)
            | u32::from(b4 & 0x3f);
        if !is_cont(b2) || !is_cont(b3) || !is_cont(b4) || !(0x10000..=0x10ffff).contains(&uc) {
            return Step::Malformed(utf8_malformed_n(src, 4));
        }
        Step::Char(4, char::from_u32(uc))
    } else {
        Step::Malformed(1)
    }
}

/// One step of `UnicodeDecoder.decodeLoop`.
fn utf16_step(src: &[u8], current: &mut ByteOrder, default: ByteOrder) -> Step {
    if src.len() < 2 {
        return Step::Underflow;
    }
    let (b1, b2) = (u16::from(src[0]), u16::from(src[1]));
    if *current == ByteOrder::None {
        match (b1 << 8) | b2 {
            0xfeff => {
                *current = ByteOrder::Big;
                return Step::Char(2, None);
            }
            0xfffe => {
                *current = ByteOrder::Little;
                return Step::Char(2, None);
            }
            _ => *current = default,
        }
    }
    let unit = |a: u16, b: u16| {
        if *current == ByteOrder::Big {
            (a << 8) | b
        } else {
            (b << 8) | a
        }
    };
    let c = unit(b1, b2);
    if (0xd800..=0xdfff).contains(&c) {
        if c <= 0xdbff {
            if src.len() < 4 {
                return Step::Underflow;
            }
            let c2 = unit(u16::from(src[2]), u16::from(src[3]));
            if !(0xdc00..=0xdfff).contains(&c2) {
                return Step::Malformed(4);
            }
            let cp = 0x10000 + ((u32::from(c) - 0xd800) << 10) + (u32::from(c2) - 0xdc00);
            return Step::Char(4, char::from_u32(cp));
        }
        return Step::Malformed(2);
    }
    Step::Char(2, char::from_u32(u32::from(c)))
}

/// One step of `UTF_32Coder.Decoder.decodeLoop`.
fn utf32_step(src: &[u8], expected: ByteOrder, current: &mut ByteOrder) -> Step {
    if src.len() < 4 {
        return Step::Underflow;
    }
    let be = u32::from_be_bytes([src[0], src[1], src[2], src[3]]);
    if *current == ByteOrder::None {
        if be == 0x0000_feff && expected != ByteOrder::Little {
            *current = ByteOrder::Big;
            return Step::Char(4, None);
        } else if be == 0xfffe_0000 && expected != ByteOrder::Big {
            *current = ByteOrder::Little;
            return Step::Char(4, None);
        }
        *current = if expected == ByteOrder::None {
            ByteOrder::Big
        } else {
            expected
        };
    }
    let cp = if *current == ByteOrder::Big {
        be
    } else {
        u32::from_le_bytes([src[0], src[1], src[2], src[3]])
    };
    if cp <= 0x10ffff {
        // a surrogate code point is a lone Java char: U+FFFD here
        Step::Char(4, Some(char::from_u32(cp).unwrap_or(REPLACEMENT)))
    } else {
        Step::Malformed(4)
    }
}

impl Charset {
    /// `newDecoder()`, or `None` when no decoder is ported for this
    /// charset.
    pub fn new_decoder(&self) -> Option<CharsetDecoder> {
        CharsetDecoder::new(*self)
    }

    /// Whether [`new_decoder`](Self::new_decoder) has a decoder.
    pub fn can_decode(&self) -> bool {
        matches!(
            self.name(),
            "UTF-8"
                | "UTF-16"
                | "x-UTF-16LE-BOM"
                | "UTF-16BE"
                | "UTF-16LE"
                | "UTF-32"
                | "UTF-32BE"
                | "UTF-32LE"
                | "X-UTF-32BE-BOM"
                | "X-UTF-32LE-BOM"
                | "ISO-2022-KR"
                | "ISO-2022-CN"
        ) || (!self.is_jdk() && matches!(self.name(), "replacement" | "x-user-defined"))
            || SINGLE_BYTE_TABLES.contains_key(self.name())
            || whatwg(self.name()).is_some()
    }

    /// The byte-to-char table of a single-byte charset (one UTF-16 unit
    /// per byte value, U+FFFD where unmapped), or `None` for any other
    /// charset or one without a ported decoder.
    pub fn single_byte_table(&self) -> Option<[u16; 256]> {
        if !self.is_jdk() && self.name() == "x-user-defined" {
            return Some(std::array::from_fn(|b| {
                if b < 0x80 {
                    b as u16
                } else {
                    0xF700 + b as u16
                }
            }));
        }
        SINGLE_BYTE_TABLES.get(self.name()).copied()
    }

    /// `string.getBytes(charset)`: an unmappable char (code point) becomes
    /// `?`. `None` for a charset whose encoder is not ported: only the
    /// Unicode encodings (`UTF-16` and `UTF-32` with Java's BOM rules) and
    /// the single-byte charsets are.
    pub fn encode(&self, s: &str) -> Option<Vec<u8>> {
        let utf16 = |big: bool, bom: bool| {
            let mut out = Vec::with_capacity(2 * s.len() + 2);
            let mut push = |u: u16| {
                out.extend(if big {
                    u.to_be_bytes()
                } else {
                    u.to_le_bytes()
                })
            };
            if bom {
                push(0xFEFF);
            }
            s.encode_utf16().for_each(&mut push);
            out
        };
        let utf32 = |big: bool, bom: bool| {
            let mut out = Vec::with_capacity(4 * s.len() + 4);
            let mut push = |c: u32| {
                out.extend(if big {
                    c.to_be_bytes()
                } else {
                    c.to_le_bytes()
                })
            };
            if bom {
                push(0xFEFF);
            }
            s.chars().for_each(|c| push(c as u32));
            out
        };
        if !self.is_jdk() {
            return None;
        }
        Some(match self.name() {
            "UTF-8" => s.as_bytes().to_vec(),
            // Java's UTF-16 encoder writes a big-endian BOM
            "UTF-16" => utf16(true, true),
            "UTF-16BE" => utf16(true, false),
            "UTF-16LE" => utf16(false, false),
            "x-UTF-16LE-BOM" => utf16(false, true),
            "UTF-32" | "UTF-32BE" => utf32(true, false),
            "UTF-32LE" => utf32(false, false),
            "X-UTF-32BE-BOM" => utf32(true, true),
            "X-UTF-32LE-BOM" => utf32(false, true),
            name => {
                let table = SINGLE_BYTE_TABLES.get(name)?;
                let mut reverse: HashMap<u16, u8> = HashMap::new();
                for (b, &u) in table.iter().enumerate() {
                    if u != 0xFFFD {
                        reverse.entry(u).or_insert(b as u8);
                    }
                }
                s.chars()
                    .map(|c| {
                        u16::try_from(c as u32)
                            .ok()
                            .and_then(|u| reverse.get(&u).copied())
                            .unwrap_or(b'?')
                    })
                    .collect()
            }
        })
    }

    /// `new String(bytes, charset)`; `None` when no decoder is ported.
    pub fn decode(&self, bytes: &[u8]) -> Option<String> {
        let mut decoder = self.new_decoder()?;
        let mut out = String::with_capacity(bytes.len());
        decoder.decode(bytes, true, &mut out);
        Some(out)
    }
}
