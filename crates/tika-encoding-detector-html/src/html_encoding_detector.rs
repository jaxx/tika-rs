// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.html.HtmlEncodingDetector`.

use std::collections::HashSet;
use std::io;
use std::sync::LazyLock;

use tika_core::detect::{EncodingDetector, EncodingResult, ResultType};
use tika_core::io::TikaInputStream;
use tika_core::java::io::InputStream;
use tika_core::java::nio::charset::Charset;
use tika_core::java::regex::{CASE_INSENSITIVE, DOTALL, JavaRegex};
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;
use tika_core::utils::charset_utils;

use crate::{read_fully, tika_html_charset_aliases};

/// TIKA-357: a bigger buffer for meta tag sniffing (was 4K).
const DEFAULT_MARK_LIMIT: i32 = 8192;

static HTTP_META_PATTERN: LazyLock<JavaRegex> = LazyLock::new(|| {
    JavaRegex::compile(r"<\s*meta(?:/|\s+)([^<>]+)", CASE_INSENSITIVE | DOTALL)
        .expect("valid pattern")
});

/// Matches both `<meta http-equiv="content-type" content="text/html;
/// charset=xyz"/>` and HTML5 `<meta charset="xyz">`, strictly
/// (`[-_:.a-z0-9]+`).
static FLEXIBLE_CHARSET_ATTR_PATTERN: LazyLock<JavaRegex> = LazyLock::new(|| {
    JavaRegex::compile(
        r#"\bcharset\s*=\s*(?:['\"]\s*)?([-_:\.a-z0-9]+)"#,
        CASE_INSENSITIVE | DOTALL,
    )
    .expect("valid pattern")
});

static HTML_COMMENT_PATTERN: LazyLock<JavaRegex> =
    LazyLock::new(|| JavaRegex::new("<!--.*?(-->|$)").expect("valid pattern"));

/// TIKA-2592: charsets Java knows but IANA does not (`unicode`, ...) are
/// ignored in meta tags (`StandardCharsets_unsupported_by_IANA.txt`).
static CHARSETS_UNSUPPORTED_BY_IANA: LazyLock<HashSet<String>> = LazyLock::new(|| {
    include_str!("StandardCharsets_unsupported_by_IANA.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| tika_html_charset_aliases::java_trim(line).to_lowercase())
        .filter(|line| !line.is_empty())
        .collect()
});

/// `HtmlEncodingDetector.Config`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HtmlEncodingDetectorConfig {
    pub mark_limit: i32,
}

impl Default for HtmlEncodingDetectorConfig {
    fn default() -> Self {
        HtmlEncodingDetectorConfig {
            mark_limit: DEFAULT_MARK_LIMIT,
        }
    }
}

impl HtmlEncodingDetectorConfig {
    pub fn get_mark_limit(&self) -> i32 {
        self.mark_limit
    }

    pub fn set_mark_limit(&mut self, mark_limit: i32) {
        self.mark_limit = mark_limit;
    }
}

/// `HtmlEncodingDetector`: the charset a `Content-Type` http-equiv or
/// HTML5 `charset` meta tag near the start of the document names. Useful
/// among closely related encodings (ISO-8859-*) that statistics confuse.
#[derive(Debug, Clone, Default)]
pub struct HtmlEncodingDetector {
    default_config: HtmlEncodingDetectorConfig,
}

impl HtmlEncodingDetector {
    pub fn new() -> Self {
        Self::default()
    }

    /// `new HtmlEncodingDetector(Config)`.
    pub fn with_config(config: HtmlEncodingDetectorConfig) -> Self {
        HtmlEncodingDetector {
            default_config: config,
        }
    }

    pub fn get_default_config(&self) -> &HtmlEncodingDetectorConfig {
        &self.default_config
    }

    /// `asciiReadableCharset`: a meta naming UTF-16 or UTF-32 means UTF-8
    /// (WHATWG prescan): the meta was read as ASCII, so the bytes are not
    /// UTF-16; a BOM or the statistics still speak for those.
    pub fn ascii_readable_charset(charset: Charset) -> Charset {
        let name = charset.name();
        if name.starts_with("UTF-16") || name.starts_with("UTF-32") {
            Charset::for_name("UTF-8").expect("UTF-8")
        } else {
            charset
        }
    }
}

/// `containsMetaTag`: `<`, ASCII whitespace, then `meta` in any case. A
/// necessary condition for [`HTTP_META_PATTERN`] to match.
fn contains_meta_tag(buf: &[u8]) -> bool {
    for i in 0..buf.len() {
        if buf[i] != b'<' {
            continue;
        }
        let mut j = i + 1;
        while j < buf.len() && matches!(buf[j], b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r') {
            j += 1;
        }
        if j + 4 <= buf.len()
            && buf[j] | 0x20 == b'm'
            && buf[j + 1] | 0x20 == b'e'
            && buf[j + 2] | 0x20 == b't'
            && buf[j + 3] | 0x20 == b'a'
        {
            return true;
        }
    }
    false
}

/// `new String(bytes, US_ASCII)`: each byte from 0x80 up is U+FFFD.
fn ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| if b < 0x80 { char::from(b) } else { '\u{FFFD}' })
        .collect()
}

/// `HTML_COMMENT_PATTERN.matcher(s).replaceAll(" ")`.
fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    while let Some(m) = HTML_COMMENT_PATTERN.find_at(s, last) {
        out.push_str(&s[last..m.start()]);
        out.push(' ');
        // the match is never empty: it starts with "<!--"
        last = m.end();
    }
    out.push_str(&s[last..]);
    out
}

/// `findCharset`: the first valid charset of the first meta tag that has
/// one.
fn find_charset(s: &str) -> Option<Charset> {
    let mut from = 0;
    while let Some(equiv) = HTTP_META_PATTERN.find_at(s, from) {
        from = equiv.end();
        let attrs = equiv.group(1).expect("group 1");
        let mut at = 0;
        while let Some(m) = FLEXIBLE_CHARSET_ATTR_PATTERN.find_at(attrs, at) {
            at = m.end();
            let cand = m.group(1).expect("group 1");
            if CHARSETS_UNSUPPORTED_BY_IANA.contains(&cand.to_lowercase()) {
                continue;
            }
            if let Some(aliased) = tika_html_charset_aliases::resolve(cand) {
                return Some(aliased);
            }
            if charset_utils::is_supported(Some(cand))
                && let Ok(cs) = charset_utils::for_name(Some(cand))
            {
                return Some(cs);
            }
        }
    }
    None
}

impl EncodingDetector for HtmlEncodingDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        let Some(tis) = tis else {
            return Ok(Vec::new());
        };
        // Java: a negative limit fails allocating the buffer
        let mark_limit = usize::try_from(self.default_config.mark_limit)
            .map_err(|_| io::Error::other("Negative mark limit"))?;
        tis.mark(mark_limit);
        let mut buffer = vec![0u8; mark_limit];
        let n = read_fully(tis, &mut buffer);
        tis.reset()?;
        let buffer = &buffer[..n?];
        // findCharset only ever matches a meta tag: skip the decode and the
        // comment stripping when there is none
        if !contains_meta_tag(buffer) {
            return Ok(Vec::new());
        }
        let head = ascii(buffer);
        let has_comment = head.contains("<!--");
        let head_no_comments = if has_comment {
            strip_comments(&head)
        } else {
            head.clone()
        };
        let mut charset = find_charset(&head_no_comments);
        if charset.is_none() && has_comment {
            charset = find_charset(&head);
        }
        let Some(charset) = charset else {
            return Ok(Vec::new());
        };
        let charset = Self::ascii_readable_charset(charset);
        Ok(vec![EncodingResult::with_type(
            charset,
            1.0,
            Some(charset.name()),
            ResultType::Declarative,
        )])
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.html.HtmlEncodingDetector"
    }
}
