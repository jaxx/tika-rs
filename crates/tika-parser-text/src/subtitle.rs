// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.subtitle.SubtitleParser`.

use std::collections::{BTreeSet, HashMap};
use std::io;
use std::sync::{Arc, LazyLock};

use regex::Regex;
use tika_core::detect::{AutoDetectReader, EncodingDetector};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::java::io::Reader;
use tika_core::java::{java_is_blank, java_strip};
use tika_core::metadata::{Metadata, http_headers, tika_core_properties as tcp};
use tika_core::mime::MediaType;
use tika_core::parser::{AbstractEncodingDetectorParser, ParseContext, Parser};
use tika_core::sax::{Attributes, ContentHandler, XhtmlContentHandler};

fn vtt() -> MediaType {
    MediaType::new("text", "vtt")
}

fn subrip() -> MediaType {
    MediaType::new("application", "x-subrip")
}

/// `MAX_LINE_CHARS`: longer lines are split, not buffered (a hostile file
/// may be one endless line). Counted in UTF-16 units, as Java's.
pub const MAX_LINE_CHARS: usize = 64 * 1024;

// Java's `\s`, `\S`, `.` and `\d` are ASCII (and `.` stops at the line
// terminators); the regex crate's are Unicode, so they are spelled out.
macro_rules! ws {
    () => {
        r"[\t\n\x0B\x0C\r ]"
    };
}
macro_rules! time {
    () => {
        r"((?:[0-9]{1,9}:)?[0-9]{1,2}:[0-9]{1,2}(?:[.,:][0-9]{1,3})?)"
    };
}

/// `TIMING`: `[hh:]mm:ss[.,]mmm`, lenient on digit counts and separator,
/// as real SRT is.
static TIMING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        "^",
        ws!(),
        "*",
        time!(),
        ws!(),
        "*-->(?:",
        ws!(),
        "*",
        time!(),
        ")?"
    ))
    .unwrap()
});

/// `LANGUAGE_HEADER` (`CASE_INSENSITIVE` without `UNICODE_CASE`: ASCII
/// folding), used with `matches()`.
static LANGUAGE_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\A[Ll][Aa][Nn][Gg][Uu][Aa][Gg][Ee]",
        ws!(),
        "*:",
        ws!(),
        r"*([^\t\n\x0B\x0C\r ][^\n\r\u{85}\u{2028}\u{2029}]{0,63})\z"
    ))
    .unwrap()
});

/// `VTT_TAG`: WebVTT escapes `<`, so every `<` opens a tag (class, voice,
/// lang, ruby, timestamp).
static VTT_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new("<[^>]*>?").unwrap());

/// `SRT_TAG`: SubRip has no escaping; the tags players honor.
static SRT_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        "</?(?:[iI]|[bB]|[uU]|[sS]|[fF][oO][nN][tT])(?:",
        ws!(),
        "[^<>]*)?>"
    ))
    .unwrap()
});

/// `ANY_TAG`
static ANY_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        "<(/?)([A-Za-z][A-Za-z0-9_-]*)(",
        ws!(),
        "[^<>]*)?>"
    ))
    .unwrap()
});

/// `SSA_OVERRIDE`: SSA override blocks some SubRip writers carry over,
/// e.g. `{\an8}`.
static SSA_OVERRIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\\[^{}]*\}").unwrap());

/// `VTT_ENTITY`
static VTT_ENTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("&(amp|lt|gt|nbsp|lrm|rlm|#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6});").unwrap()
});

/// `SubtitleParser`: WebVTT (`text/vtt`) and SubRip
/// (`application/x-subrip`) subtitles. Each cue becomes
/// `<div class="cue" data-start data-end data-id>` with its text in `<p>`;
/// times are normalized to `HH:MM:SS.mmm`. WebVTT `NOTE` blocks become
/// `<div class="note">`, a header `Language:` sets `dc:language`; styling
/// markup, cue settings and `STYLE`/`REGION` blocks are dropped. Lenient
/// about the common SubRip defects: missing blank lines between cues and
/// blank lines inside a cue.
#[derive(Debug, Clone, Default)]
pub struct SubtitleParser {
    encoding_detector: AbstractEncodingDetectorParser,
}

impl SubtitleParser {
    /// `new SubtitleParser()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `new SubtitleParser(encodingDetector)`.
    pub fn with_encoding_detector(encoding_detector: Arc<dyn EncodingDetector>) -> Self {
        SubtitleParser {
            encoding_detector: AbstractEncodingDetectorParser::with_encoding_detector(
                encoding_detector,
            ),
        }
    }
}

impl Parser for SubtitleParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [vtt(), subrip()].into_iter().collect()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let declared = metadata
            .get(&http_headers::CONTENT_TYPE)
            .and_then(MediaType::parse);
        let is_vtt = declared.is_some_and(|d| d.base_type() == vtt());
        let media_type = if is_vtt { vtt() } else { subrip() };
        let detector = self.encoding_detector.get_encoding_detector_for(context);
        let mut reader = AutoDetectReader::new(tis, metadata, detector.as_ref())?;
        let charset = reader.get_charset();
        metadata.set(
            &http_headers::CONTENT_TYPE,
            media_type.with_param("charset", charset.name()).as_str(),
        );
        metadata.set(&http_headers::CONTENT_ENCODING, charset.name());

        let mut lines = LineReader::new(&mut reader);
        // the WebVTT header block comes before any element is written, so it
        // is read before the handler borrows the metadata: its `Language:`
        // reaches the lazily written XHTML head, as Java's does
        let start = read_header(&mut lines, metadata, is_vtt)?;
        let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
        xhtml.start_document()?;
        let written = CueWriter::new(&mut xhtml, is_vtt, start.block).write(&mut lines, start);
        let ended = xhtml.end_document();
        written.and(ended)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.subtitle.SubtitleParser"
    }

    fn as_encoding_detector_parser(&self) -> Option<&AbstractEncodingDetectorParser> {
        Some(&self.encoding_detector)
    }
}

/// `normalizeTime(raw)`: `HH:MM:SS.mmm` for a time [`TIMING`] matched, or
/// `None` if out of range.
pub fn normalize_time(raw: &str) -> Option<String> {
    // TIMING guarantees 2-4 digit runs separated by ':', '.' or ','
    let bytes = raw.as_bytes();
    let mut starts = [0usize; 4];
    let mut ends = [0usize; 4];
    let mut n = 0;
    let mut fraction = false;
    for i in 0..=bytes.len() {
        if i == bytes.len() || !bytes[i].is_ascii_digit() {
            ends[n] = i;
            n += 1;
            if i < bytes.len() {
                fraction |= bytes[i] != b':';
                starts[n] = i + 1;
            }
        }
    }
    fraction |= n == 4;
    let whole = if fraction { n - 1 } else { n };
    let field = |k: usize| &raw[starts[k]..ends[k]];
    let h: u64 = if whole == 3 {
        field(0).parse().ok()?
    } else {
        0
    };
    let m: u32 = field(whole - 2).parse().ok()?;
    let s: u32 = field(whole - 1).parse().ok()?;
    if m > 59 || s > 59 {
        return None;
    }
    let millis = if fraction {
        format!("{:0<3}", field(n - 1))
    } else {
        "000".to_string()
    };
    Some(format!("{h:02}:{m:02}:{s:02}.{millis}"))
}

/// `clean(line, vtt)`: a cue line's text without its markup.
pub fn clean(line: &str, vtt: bool) -> String {
    let tag = line.contains('<');
    if vtt {
        if !tag {
            return decode_entities(line);
        }
        return decode_entities(&VTT_TAG.replace_all(line, ""));
    }
    let mut line = line.to_string();
    if tag {
        line = SRT_TAG.replace_all(&line, "").into_owned();
        if line.contains('<') {
            line = unwrap_tag_pairs(&line);
        }
    }
    if line.contains('{') {
        SSA_OVERRIDE.replace_all(&line, "").into_owned()
    } else {
        line
    }
}

/// `unwrapTagPairs`: removes each open tag that a later same-name close
/// tag matches, and that close tag.
fn unwrap_tag_pairs(line: &str) -> String {
    let mut open: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
    let mut drop = vec![false; line.len()];
    let mut any = false;
    for c in ANY_TAG.captures_iter(line) {
        let whole = c.get(0).unwrap();
        let name = c[2].to_ascii_lowercase();
        if c[1].is_empty() {
            open.entry(name)
                .or_default()
                .push((whole.start(), whole.end()));
            continue;
        }
        let bare = c.get(3).is_none_or(|a| java_is_blank(a.as_str()));
        if bare && let Some((s, e)) = open.get_mut(&name).and_then(Vec::pop) {
            drop[s..e].fill(true);
            drop[whole.range()].fill(true);
            any = true;
        }
    }
    if !any {
        return line.to_string();
    }
    line.char_indices()
        .filter(|(i, _)| !drop[*i])
        .map(|(_, c)| c)
        .collect()
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    VTT_ENTITY
        .replace_all(s, |c: &regex::Captures<'_>| entity(&c[1], &c[0]))
        .into_owned()
}

fn entity(name: &str, raw: &str) -> String {
    match name {
        "amp" => return "&".into(),
        "lt" => return "<".into(),
        "gt" => return ">".into(),
        "nbsp" => return "\u{A0}".into(),
        "lrm" => return "\u{200E}".into(),
        "rlm" => return "\u{200F}".into(),
        _ => {}
    }
    let hex = name.len() > 1 && matches!(name.as_bytes()[1], b'x' | b'X');
    let digits = &name[if hex { 2 } else { 1 }..];
    let cp = u32::from_str_radix(digits, if hex { 16 } else { 10 }).unwrap_or(0);
    // char::from_u32 rejects surrogates and values past U+10FFFF
    match char::from_u32(cp) {
        Some(c) if cp > 0 => c.to_string(),
        _ => raw.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    None,
    Header,
    Note,
    Skip,
    Cue,
}

/// `CueWriter`
struct CueWriter<'w, 'a, 'm> {
    xhtml: &'w mut XhtmlContentHandler<'a, 'm>,
    vtt: bool,
    block: Block,
    pending_cue: Option<Attributes>,
    pending_id: Option<String>,
    div_open: bool,
    p_open: bool,
}

/// `timing(s)`: the [`TIMING`] match's two times.
fn timing(s: Option<&str>) -> Option<(String, Option<String>)> {
    let s = s?;
    if !s.contains("-->") {
        return None;
    }
    let c = TIMING.captures(s)?;
    Some((c[1].to_string(), c.get(2).map(|m| m.as_str().to_string())))
}

/// `isCueNumber`
fn is_cue_number(line: &str) -> bool {
    let s = java_strip(line);
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `startsWithKeyword`
fn starts_with_keyword(line: &str, keyword: &str) -> bool {
    line.starts_with(keyword)
        && matches!(
            line.as_bytes().get(keyword.len()),
            None | Some(b' ' | b'\t')
        )
}

/// Where [`CueWriter::write`] picks up after [`read_header`]: the line to
/// write next and the loop's state at it.
struct Start {
    line: Option<String>,
    block: Block,
    block_start: bool,
    first: bool,
}

/// The first lines of `CueWriter.write`'s loop when they are a WebVTT
/// header block: a `WEBVTT` line and the lines up to a blank or timing
/// line, which write nothing; a `Language:` line sets `dc:language`.
fn read_header(
    lines: &mut LineReader<'_>,
    metadata: &mut Metadata,
    vtt: bool,
) -> Result<Start, TikaError> {
    let first = lines.next()?;
    let is_header = vtt
        && first.as_deref().is_some_and(|l| {
            let l = l.strip_prefix('\u{FEFF}').unwrap_or(l);
            !java_is_blank(l) && starts_with_keyword(l, "WEBVTT")
        });
    if !is_header {
        return Ok(Start {
            line: first,
            block: Block::None,
            block_start: true,
            first: true,
        });
    }
    loop {
        let line = lines.next()?;
        match line.as_deref() {
            Some(l) if !java_is_blank(l) && timing(Some(l)).is_none() => {
                if let Some(c) = LANGUAGE_HEADER.captures(l) {
                    metadata.set(&tcp::LANGUAGE, java_strip(&c[1]));
                }
            }
            // the blank line ending the header, a cue right after it or the
            // end
            _ => {
                return Ok(Start {
                    line,
                    block: Block::Header,
                    block_start: false,
                    first: false,
                });
            }
        }
    }
}

impl<'w, 'a, 'm> CueWriter<'w, 'a, 'm> {
    fn new(xhtml: &'w mut XhtmlContentHandler<'a, 'm>, vtt: bool, block: Block) -> Self {
        CueWriter {
            xhtml,
            vtt,
            block,
            pending_cue: None,
            pending_id: None,
            div_open: false,
            p_open: false,
        }
    }

    fn write(mut self, lines: &mut LineReader<'_>, start: Start) -> Result<(), TikaError> {
        let result = self.write_lines(lines, start);
        // Java's finally
        let closed = self.close_div();
        result.and(closed)
    }

    fn write_lines(&mut self, lines: &mut LineReader<'_>, start: Start) -> Result<(), TikaError> {
        let mut block_start = start.block_start;
        let mut first = start.first;
        let mut line = start.line;
        while let Some(mut current) = line {
            let next = lines.next()?;
            if first && let Some(rest) = current.strip_prefix('\u{FEFF}') {
                current = rest.to_string();
            }
            if java_is_blank(&current) {
                self.close_p()?;
                if self.block != Block::Cue {
                    self.close_div()?;
                    self.block = Block::None;
                }
                block_start = true;
            } else if block_start && self.vtt && self.start_meta_block(&current, first)? {
                block_start = false;
            } else {
                self.line(&current, next.as_deref(), block_start)?;
                block_start = false;
            }
            first = false;
            line = next;
        }
        Ok(())
    }

    fn start_meta_block(&mut self, line: &str, first: bool) -> Result<bool, TikaError> {
        if first && starts_with_keyword(line, "WEBVTT") {
            self.block = Block::Header;
        } else if starts_with_keyword(line, "NOTE") {
            self.close_div()?;
            self.block = Block::Note;
            self.text(&line[4..])?;
        } else if starts_with_keyword(line, "STYLE") || starts_with_keyword(line, "REGION") {
            self.close_div()?;
            self.block = Block::Skip;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    fn line(&mut self, line: &str, next: Option<&str>, block_start: bool) -> Result<(), TikaError> {
        let timing_line = timing(Some(line));
        // a cue right after the header, without the blank line the spec
        // requires
        if self.block == Block::Header && timing_line.is_some() {
            self.block = Block::None;
        }
        match self.block {
            // read_header took the header's other lines
            Block::Header | Block::Skip => return Ok(()),
            Block::Note => return self.text(line),
            _ => {}
        }
        if let Some((start, end)) = timing_line {
            self.close_div()?;
            self.block = Block::Cue;
            let mut cue = Attributes::new();
            cue.add_attribute("", "class", "class", "CDATA", "cue");
            add_time(&mut cue, "data-start", &start);
            if let Some(end) = end {
                add_time(&mut cue, "data-end", &end);
            }
            if let Some(id) = self.pending_id.take() {
                cue.add_attribute("", "data-id", "data-id", "CDATA", &id);
            }
            self.pending_cue = Some(cue);
        } else if timing(next).is_some()
            && (if self.vtt {
                block_start
            } else {
                is_cue_number(line)
            })
        {
            // a cue identifier; any other line here is text missing its
            // blank line
            self.pending_id = Some(java_strip(line).to_string());
        } else {
            self.text(line)?;
        }
        Ok(())
    }

    fn text(&mut self, line: &str) -> Result<(), TikaError> {
        let cleaned = if self.block == Block::Note {
            java_strip(line).to_string()
        } else {
            java_strip(&clean(line, self.vtt)).to_string()
        };
        if cleaned.is_empty() {
            return Ok(());
        }
        if !self.div_open {
            if self.block == Block::Note {
                self.xhtml.start_element_with("div", "class", "note")?;
            } else if let Some(cue) = &self.pending_cue {
                self.xhtml.start_element_attrs("div", cue)?;
            } else {
                // text with no timing yet, e.g. a file that starts mid-cue
                self.xhtml.start_element_with("div", "class", "cue")?;
                self.block = Block::Cue;
            }
            self.pending_cue = None;
            self.div_open = true;
        }
        if !self.p_open {
            self.xhtml.start_element_named("p")?;
            self.p_open = true;
        } else {
            self.xhtml.characters_str("\n")?;
        }
        self.xhtml.characters_str(cleaned.as_str())?;
        Ok(())
    }

    fn close_p(&mut self) -> Result<(), TikaError> {
        if self.p_open {
            self.xhtml.end_element_named("p")?;
            self.p_open = false;
        }
        Ok(())
    }

    fn close_div(&mut self) -> Result<(), TikaError> {
        self.close_p()?;
        if self.div_open {
            self.xhtml.end_element_named("div")?;
            self.div_open = false;
        }
        self.pending_cue = None;
        Ok(())
    }
}

/// `addTime`: an attribute for a time in range.
fn add_time(cue: &mut Attributes, name: &str, raw: &str) {
    if let Some(t) = normalize_time(raw) {
        cue.add_attribute("", name, name, "CDATA", &t);
    }
}

/// `LineReader`: lines split on LF, CRLF or CR; a line over
/// [`MAX_LINE_CHARS`] comes back in pieces.
pub struct LineReader<'r> {
    reader: &'r mut dyn Reader,
    buf: Vec<char>,
    pos: usize,
    /// 1 after a CR, 2 after CR CR: CR CR LF is one break, a doubled CRLF
    /// conversion
    crs: u8,
}

impl<'r> LineReader<'r> {
    /// `new LineReader(reader)`.
    pub fn new(reader: &'r mut dyn Reader) -> Self {
        LineReader {
            reader,
            buf: Vec::new(),
            pos: 0,
            crs: 0,
        }
    }

    /// `next()`: the next line, `None` at the end.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> io::Result<Option<String>> {
        let mut sb: Option<String> = None;
        // UTF-16 units in sb
        let mut units = 0;
        loop {
            if self.pos == self.buf.len() {
                let mut chunk = String::new();
                let len = self.reader.read_chars(&mut chunk, 8192)?;
                self.buf = chunk.chars().collect();
                self.pos = 0;
                if len == 0 || self.buf.is_empty() {
                    self.buf.clear();
                    if self.crs == 2 {
                        self.crs = 0;
                        return Ok(Some(String::new()));
                    }
                    return Ok(sb);
                }
            }
            let c = self.buf[self.pos];
            self.pos += 1;
            if self.crs == 1 {
                self.crs = 0;
                if c == '\n' {
                    continue;
                }
                if c == '\r' {
                    self.crs = 2;
                    continue;
                }
            } else if self.crs == 2 {
                self.crs = 0;
                if c == '\n' {
                    continue;
                }
                // the second CR ended an empty line; c starts the next one
                self.pos -= 1;
                return Ok(Some(String::new()));
            }
            let s = sb.get_or_insert_with(String::new);
            if c == '\n' {
                return Ok(sb);
            }
            if c == '\r' {
                self.crs = 1;
                return Ok(sb);
            }
            s.push(c);
            units += c.len_utf16();
            if units >= MAX_LINE_CHARS {
                return Ok(sb);
            }
        }
    }
}
