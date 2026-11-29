// SPDX-License-Identifier: Apache-2.0

//! Port of `HtmlByteStripper`: strips HTML tags from raw bytes before
//! charset detection.
//!
//! `<`, `>`, quotes and the letters of `script`/`style` are single bytes in
//! every ASCII-compatible charset the detector arbitrates between, so the
//! probe is stripped once, raw, and the shorter result fed to every
//! candidate. Not for UTF-16/32, where `<` is two or four bytes (those
//! register no tags). The bodies of `<script>` and `<style>` and comments
//! are dropped; the values of attributes holding user-visible text (`alt`,
//! `title`, ...) are kept.
//!
//! Java offsets into arrays are slices here (`src[srcOffset..][..srcLen]`,
//! `dst[dstOffset..]`); Java's in-place stripping (`src` and `dst` the same
//! array) has no Rust form and no caller.

const TEXT: u8 = 0;
const LT: u8 = 1;
const TAG_NAME: u8 = 2;
const TAG: u8 = 3;
const TAG_QUOTE_D: u8 = 4;
const TAG_QUOTE_S: u8 = 5;
const COMMENT: u8 = 6;
const RAW_BODY: u8 = 7;
const ATTR_NAME: u8 = 8;
const ATTR_AFTER_EQUALS: u8 = 9;
/// `<!DOCTYPE ...>` or `<?xml ...?>`: up to the next `>` (an internal
/// subset stops at its first nested `>`).
const DECL_OR_PI: u8 = 10;
/// Just saw `&`.
const ENTITY: u8 = 11;
const ENTITY_NAME: u8 = 12;
/// Just saw `&#`.
const ENTITY_NUM: u8 = 13;
const ENTITY_DEC: u8 = 14;
const ENTITY_HEX: u8 = 15;

/// The longest entity body (bytes after `&`, prefix included, `;` not):
/// covers `&nbsp;`, `&hellip;` and the like, and bounds pathological input.
const MAX_ENTITY_BODY_LEN: usize = 16;

const SCRIPT: &[u8] = b"script";
const STYLE: &[u8] = b"style";
const END_SCRIPT: &[u8] = b"</script";
const END_STYLE: &[u8] = b"</style";

/// Attributes whose values are text users see (`value` and `content` are
/// not: IDs, base64, charset declarations).
const TEXT_ATTRS: &[&[u8]] = &[
    b"alt",
    b"title",
    b"placeholder",
    b"aria-label",
    b"summary",
    b"label",
];

/// `HtmlByteStripper.Result`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StripResult {
    /// Content bytes written to the destination.
    pub length: usize,
    /// Well-formed tags parsed, comments included; `0` means no markup.
    pub tag_count: usize,
    /// Well-formed entities stripped from text.
    pub entity_count: usize,
}

/// `strip(src, srcOffset, srcLen, dst, dstOffset)`: tags and entities
/// (the charset-detection form).
pub fn strip(src: &[u8], dst: &mut [u8]) -> StripResult {
    strip_tags_and_entities(src, dst)
}

/// `stripTagsAndEntities`: entities are ASCII and charset-neutral, and
/// bias the byte statistics, so they go too.
pub fn strip_tags_and_entities(src: &[u8], dst: &mut [u8]) -> StripResult {
    strip_with(src, dst, true)
}

/// `stripTags`: entities pass through (junk detection expands them later).
pub fn strip_tags(src: &[u8], dst: &mut [u8]) -> StripResult {
    strip_with(src, dst, false)
}

/// `HtmlByteStripper.Cursor`: the scan state of chunked
/// [`strip_tags_resume`] calls. Positions are absolute in the caller's
/// growing source buffer.
#[derive(Debug, Clone, Default)]
pub struct Cursor {
    state: u8,
    name_start: usize,
    raw_end: Option<&'static [u8]>,
    raw_match: usize,
    tag_count: usize,
    entity_count: usize,
    entity_start: usize,
    attr_name_start: usize,
    emit_attr_value: bool,
    written: usize,
    next: usize,
    /// where the first scan started; guards the comment lookbehind
    origin: usize,
}

impl Cursor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn content_length(&self) -> usize {
        self.written
    }

    pub fn tag_count(&self) -> usize {
        self.tag_count
    }
}

/// `stripTags(src, end, dst, cursor, isFinal)`: scans `src[cursor.next..]`
/// (`src` ends at Java's `end`), appending at `dst[cursor.written..]`.
/// Byte-identical to one [`strip_tags`] of the final buffer: a non-final
/// call holds back at a `<!` too close to the end for the comment
/// lookahead.
pub fn strip_tags_resume(src: &[u8], dst: &mut [u8], cursor: &mut Cursor, is_final: bool) {
    scan(src, dst, cursor, false, is_final);
}

fn strip_with(src: &[u8], dst: &mut [u8], drop_entities: bool) -> StripResult {
    let mut c = Cursor::new();
    scan(src, dst, &mut c, drop_entities, true);
    let mut w = c.written;
    // an unterminated entity at the end is literal text
    if matches!(
        c.state,
        ENTITY | ENTITY_NAME | ENTITY_NUM | ENTITY_DEC | ENTITY_HEX
    ) {
        for &b in &src[c.entity_start..] {
            dst[w] = b;
            w += 1;
        }
    }
    StripResult {
        length: w,
        tag_count: c.tag_count,
        entity_count: c.entity_count,
    }
}

fn scan(src: &[u8], dst: &mut [u8], c: &mut Cursor, drop_entities: bool, is_final: bool) {
    let end = src.len();
    let mut w = c.written;
    let mut state = c.state;
    let mut name_start = c.name_start;
    let mut raw_end = c.raw_end;
    let mut raw_match = c.raw_match;
    let mut tag_count = c.tag_count;
    let mut entity_count = c.entity_count;
    // the '&' of the entity in progress: a failed parse emits from here
    let mut entity_start = c.entity_start;
    let mut attr_name_start = c.attr_name_start;
    // the quoted value being read belongs to a TEXT_ATTRS attribute
    let mut emit_attr_value = c.emit_attr_value;

    macro_rules! emit {
        ($b:expr) => {{
            dst[w] = $b;
            w += 1;
        }};
    }
    // a failed entity: its bytes are text, and `b` is read as text
    macro_rules! bail_entity {
        ($i:expr, $b:expr) => {{
            for k in entity_start..$i {
                emit!(src[k]);
            }
            if $b == b'<' {
                state = LT;
            } else if $b == b'&' {
                entity_start = $i;
                state = ENTITY;
            } else {
                emit!($b);
                state = TEXT;
            }
        }};
    }
    let raw_or_text = |raw_end: Option<&[u8]>| if raw_end.is_some() { RAW_BODY } else { TEXT };

    let mut i = c.next;
    while i < end {
        let b = src[i];
        match state {
            TEXT => {
                if b == b'<' {
                    state = LT;
                } else if b == b'&' && drop_entities {
                    state = ENTITY;
                    entity_start = i;
                } else {
                    emit!(b);
                }
            }
            LT => {
                if b == b'!' && i + 2 >= end && !is_final {
                    // the comment lookahead needs two more bytes: the next
                    // call re-examines '!'
                    break;
                }
                if b == b'!' && i + 2 < end && src[i + 1] == b'-' && src[i + 2] == b'-' {
                    state = COMMENT;
                    tag_count += 1;
                    i += 2;
                } else if b == b'!' || b == b'?' {
                    state = DECL_OR_PI;
                    tag_count += 1;
                } else if b == b'/' || b.is_ascii_alphabetic() {
                    state = TAG_NAME;
                    name_start = i;
                    tag_count += 1;
                } else {
                    // a stray '<' is text; another '<' stays in LT
                    emit!(b'<');
                    if b != b'<' {
                        emit!(b);
                        state = TEXT;
                    }
                }
            }
            DECL_OR_PI => {
                if b == b'>' {
                    state = TEXT;
                }
            }
            ENTITY => {
                if b == b'#' {
                    state = ENTITY_NUM;
                } else if b.is_ascii_alphabetic() {
                    state = ENTITY_NAME;
                } else {
                    // Java keeps the state ENTITY for a second '&'
                    bail_entity!(i, b);
                }
            }
            ENTITY_NAME => {
                if b == b';' {
                    entity_count += 1;
                    state = TEXT;
                } else if !(b.is_ascii_alphabetic() && i - entity_start <= MAX_ENTITY_BODY_LEN) {
                    bail_entity!(i, b);
                }
            }
            ENTITY_NUM => {
                if b == b'x' || b == b'X' {
                    state = ENTITY_HEX;
                } else if b.is_ascii_digit() {
                    state = ENTITY_DEC;
                } else {
                    bail_entity!(i, b);
                }
            }
            ENTITY_DEC => {
                if b == b';' {
                    entity_count += 1;
                    state = TEXT;
                } else if !(b.is_ascii_digit() && i - entity_start <= MAX_ENTITY_BODY_LEN) {
                    bail_entity!(i, b);
                }
            }
            ENTITY_HEX => {
                if b == b';' {
                    entity_count += 1;
                    state = TEXT;
                } else if !(b.is_ascii_hexdigit() && i - entity_start <= MAX_ENTITY_BODY_LEN) {
                    bail_entity!(i, b);
                }
            }
            TAG_NAME => {
                if is_tag_name_terminator(b) {
                    let name = &src[name_start..i];
                    raw_end = if matches_ci(name, SCRIPT) {
                        Some(END_SCRIPT)
                    } else if matches_ci(name, STYLE) {
                        Some(END_STYLE)
                    } else {
                        None
                    };
                    if b == b'>' {
                        state = raw_or_text(raw_end);
                        raw_match = 0;
                    } else {
                        state = TAG;
                    }
                }
            }
            TAG => {
                if b == b'"' {
                    state = TAG_QUOTE_D;
                } else if b == b'\'' {
                    state = TAG_QUOTE_S;
                } else if b == b'>' {
                    state = raw_or_text(raw_end);
                    raw_match = 0;
                } else if b.is_ascii_alphabetic() || b == b'-' || b == b'_' {
                    state = ATTR_NAME;
                    attr_name_start = i;
                }
            }
            ATTR_NAME => {
                if matches!(b, b'=' | b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'>') {
                    let name = &src[attr_name_start..i];
                    emit_attr_value = TEXT_ATTRS.iter().any(|a| matches_ci(name, a));
                    if b == b'>' {
                        state = raw_or_text(raw_end);
                        raw_match = 0;
                        emit_attr_value = false;
                    } else if b == b'=' {
                        state = ATTR_AFTER_EQUALS;
                    } else {
                        // no value follows
                        emit_attr_value = false;
                        state = TAG;
                    }
                }
            }
            ATTR_AFTER_EQUALS => {
                if b == b'"' || b == b'\'' {
                    if emit_attr_value {
                        // a word separator
                        emit!(b' ');
                    }
                    state = if b == b'"' { TAG_QUOTE_D } else { TAG_QUOTE_S };
                } else if b == b'>' {
                    emit_attr_value = false;
                    state = raw_or_text(raw_end);
                    raw_match = 0;
                } else if !matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                    // an unquoted value is skipped
                    emit_attr_value = false;
                    state = TAG;
                }
            }
            TAG_QUOTE_D | TAG_QUOTE_S => {
                let quote = if state == TAG_QUOTE_D { b'"' } else { b'\'' };
                if b == quote {
                    emit_attr_value = false;
                    state = TAG;
                } else if emit_attr_value {
                    emit!(b);
                }
            }
            COMMENT => {
                if b == b'>' && i >= c.origin + 2 && src[i - 1] == b'-' && src[i - 2] == b'-' {
                    state = TEXT;
                }
            }
            RAW_BODY => {
                let target_seq = raw_end.expect("raw body has an end tag");
                if raw_match < target_seq.len() {
                    let target = target_seq[raw_match];
                    let actual = if target.is_ascii_lowercase() {
                        b | 0x20
                    } else {
                        b
                    };
                    if actual == target {
                        raw_match += 1;
                    } else {
                        raw_match = usize::from(b == b'<');
                    }
                } else if is_tag_name_terminator(b) {
                    // "</script" then a terminator: not "</scripted>"
                    raw_end = None;
                    raw_match = 0;
                    state = if b == b'>' { TEXT } else { TAG };
                } else {
                    raw_match = usize::from(b == b'<');
                }
            }
            _ => unreachable!("state {state}"),
        }
        i += 1;
    }

    c.state = state;
    c.name_start = name_start;
    c.raw_end = raw_end;
    c.raw_match = raw_match;
    c.tag_count = tag_count;
    c.entity_count = entity_count;
    c.entity_start = entity_start;
    c.attr_name_start = attr_name_start;
    c.emit_attr_value = emit_attr_value;
    c.written = w;
    c.next = i;
}

fn is_tag_name_terminator(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/')
}

/// `matchesCI`: `name` equals the lowercase `expected`, ASCII case
/// ignored.
fn matches_ci(name: &[u8], expected: &[u8]) -> bool {
    name.len() == expected.len()
        && name
            .iter()
            .zip(expected)
            .all(|(&c, &e)| c.to_ascii_lowercase() == e)
}
