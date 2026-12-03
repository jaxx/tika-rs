// SPDX-License-Identifier: Apache-2.0

//! Port of `SubtitleParserTest`.

mod common;

use std::io;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use common::*;
use regex::Regex;
use tika_core::java::io::Reader;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties as tcp};
use tika_parser_text::subtitle::{LineReader, MAX_LINE_CHARS, clean, normalize_time};

static PARAGRAPH: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?s)<p>(.*?)</p>").unwrap());

/// `new StringReader(s)`.
struct StringReader {
    chars: Vec<char>,
    pos: usize,
}

impl StringReader {
    fn new(s: &str) -> Self {
        StringReader {
            chars: s.chars().collect(),
            pos: 0,
        }
    }
}

impl Reader for StringReader {
    fn read_chars(&mut self, out: &mut String, max: usize) -> io::Result<usize> {
        let n = max.min(self.chars.len() - self.pos);
        out.extend(&self.chars[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// `parse(content, name, charset)`: through the `AutoDetectParser`.
fn parse(content: &str, name: Option<&str>, charset: &str) -> XmlResult {
    let mut metadata = Metadata::new();
    if let Some(name) = name {
        metadata.set(&tcp::RESOURCE_NAME_KEY, name);
    }
    let bytes = Charset::for_name(charset).unwrap().encode(content).unwrap();
    get_xml_bytes(&bytes, default_auto_detect_parser().as_ref(), metadata)
}

fn cues(r: &XmlResult) -> Vec<String> {
    PARAGRAPH
        .captures_iter(&r.xml)
        .map(|c| c[1].to_string())
        .collect()
}

fn content_type(r: &XmlResult) -> &str {
    r.metadata.get(&*http_headers::CONTENT_TYPE).unwrap()
}

fn assert_not_contained(needle: &str, haystack: &str) {
    assert!(!haystack.contains(needle), "{needle:?} in {haystack}");
}

// Java: SubtitleParserTest#testWebVtt
#[test]
fn test_web_vtt() {
    let vtt = "WEBVTT - a title\nKind: captions\nLanguage: de-DE\n\n\
               STYLE\n::cue { color: red }\n\n\
               REGION\nid:fred\n\n\
               NOTE a comment\nspanning two lines\n\n\
               intro\n00:00:01.000 --> 00:00:04.000 align:start\n\
               <v Roger>Never drink <b>liquid</b> <c.loud>nitrogen</c>.\n\n\
               00:05.000 --> 00:09.000\n- It will <00:06.000>perforate &amp; burn,\n\
               - you &lt;3 &#x263A;\n";
    let r = parse(vtt, Some("x.vtt"), "UTF-8");
    assert_eq!(
        vec![
            "a comment\nspanning two lines",
            "Never drink liquid nitrogen.",
            "- It will perforate &amp; burn,\n- you &lt;3 \u{263A}"
        ],
        cues(&r)
    );
    assert_contains("<div class=\"note\"><p>a comment", &r.xml);
    assert_contains(
        "<div class=\"cue\" data-start=\"00:00:01.000\" data-end=\"00:00:04.000\" \
         data-id=\"intro\"><p>Never",
        &r.xml,
    );
    assert_contains(
        "<div class=\"cue\" data-start=\"00:00:05.000\" data-end=\"00:00:09.000\">",
        &r.xml,
    );
    assert_not_contained("color", &r.xml);
    assert_not_contained("fred", &r.xml);
    assert_not_contained("align", &r.xml);
    assert_not_contained("captions", &r.xml);
    assert_eq!(Some("de-DE"), r.metadata.get(&*tcp::LANGUAGE));
    assert!(
        content_type(&r).starts_with("text/vtt; charset="),
        "{}",
        content_type(&r)
    );
}

// Java: SubtitleParserTest#testSubRip
#[test]
fn test_sub_rip() {
    let srt = "1\n00:01:14,440 --> 00:01:15,760\n<i>On peut écrire</i> {\\an8}a < b\n\n\
               2\n00:01:15,880 --> 00:01:19,520\n<font color=\"#ffffff\">deux</font>\nlignes\n";
    let r = parse(srt, Some("x.srt"), "UTF-8");
    assert_eq!(vec!["On peut écrire a &lt; b", "deux\nlignes"], cues(&r));
    assert_contains(
        "<div class=\"cue\" data-start=\"00:01:14.440\" data-end=\"00:01:15.760\" \
         data-id=\"1\">",
        &r.xml,
    );
    assert!(content_type(&r).starts_with("application/x-subrip; charset="));
}

// Java: SubtitleParserTest#testSubRipDefects
#[test]
fn test_sub_rip_defects() {
    // missing blank line before cue 2; blank line inside cue 3; dotted
    // milliseconds
    let srt = "1\n00:00:01,000 --> 00:00:02,000\nfirst\n\
               2\n00:00:03,000 --> 00:00:04,000\nsecond\n\n\
               3\n00:00:05.000 --> 00:00:06.000\nthird a\n\nthird b\n\n\
               4\n00:00:07,000 --> 00:00:08,000\n1984\n";
    let r = parse(srt, Some("x.srt"), "UTF-8");
    assert_eq!(
        vec!["first", "second", "third a", "third b", "1984"],
        cues(&r)
    );
    assert_contains(
        "data-id=\"3\"><p>third a</p>\n<p>third b</p>\n</div>",
        &r.xml,
    );
    assert_contains("data-start=\"00:00:05.000\"", &r.xml);
    assert_eq!(4, r.xml.split("<div class=\"cue\"").count() - 1);
}

// Java: SubtitleParserTest#testNormalizeTime
#[test]
fn test_normalize_time() {
    for io in [
        "00:00:05.000|00:00:05.000",
        "00:05.5|00:00:05.500",
        "1:02:03|01:02:03.000",
        "00:00:05:042|00:00:05.042",
        "123:00:01,000|123:00:01.000",
        "00:61.000|",
    ] {
        let (raw, expected) = io.split_once('|').unwrap();
        let expected = (!expected.is_empty()).then(|| expected.to_string());
        assert_eq!(expected, normalize_time(raw), "{raw}");
    }
}

// Java: SubtitleParserTest#testCrCrLfKeepsCueIds
#[test]
fn test_cr_cr_lf_keeps_cue_ids() {
    let srt = "1\r\r\n00:00:01,000 --> 00:00:02,000\r\r\none\r\r\n\r\r\n\
               2\r\r\n00:00:03,000 --> 00:00:04,000\r\r\ntwo\r\r\n";
    let r = parse(srt, Some("x.srt"), "UTF-8");
    assert_eq!(vec!["one", "two"], cues(&r));
    assert_contains("data-id=\"2\"", &r.xml);
}

fn lines(s: &str) -> Vec<String> {
    let mut source = StringReader::new(s);
    let mut reader = LineReader::new(&mut source);
    let mut out = Vec::new();
    while let Some(l) = reader.next().unwrap() {
        out.push(l);
    }
    out
}

// Java: SubtitleParserTest#testLineReaderBreaks
#[test]
fn test_line_reader_breaks() {
    // CR CR LF is one break; CR CR without LF still ends an empty line (old
    // Mac endings)
    assert_eq!(
        vec!["a", "b", "", "", "c", ""],
        lines("a\r\r\nb\r\r\rc\r\r")
    );
    assert_eq!(vec!["a", "", "b"], lines("a\r\n\r\nb"));
}

// Java: SubtitleParserTest#testSubRipUnknownTagPairs
#[test]
fn test_sub_rip_unknown_tag_pairs() {
    assert_eq!(
        "hide closed pairs and show text",
        clean(
            "<x par=5>hide closed pairs</x> and <y><z>show</z> text</Y>",
            false
        )
    );
    assert_eq!(
        "<open>left alone, a < b",
        clean("<open>left alone, a < b", false)
    );
}

// Java: SubtitleParserTest#testCrossedTagPairs
#[test]
fn test_crossed_tag_pairs() {
    assert_eq!("x", clean("<p><q></p></q>x", false));
    assert_eq!("<a>y</c>", clean("<a>y</c>", false));
}

// Java: SubtitleParserTest#testLongTagLineStaysLinear
#[test]
fn test_long_tag_line_stays_linear() {
    let started = Instant::now();
    let n = MAX_LINE_CHARS / 8;
    let unmatched = "<a>".repeat(n) + &"</c>".repeat(n);
    assert_eq!(unmatched, clean(&unmatched, false));
    assert_eq!(
        "text",
        clean(&("<a>".repeat(n) + "text" + &"</a>".repeat(n)), false)
    );
    // Java: @Timeout(10)
    assert!(started.elapsed() < Duration::from_secs(10));
}

// Java: SubtitleParserTest#testVttCueRightAfterHeader
#[test]
fn test_vtt_cue_right_after_header() {
    let vtt = "WEBVTT\nLanguage: en\n00:00.000 --> 00:01.000\nHello\n\n\
               00:02.000 --> 00:03.000\nBye\n";
    let r = parse(vtt, Some("x.vtt"), "UTF-8");
    assert_eq!(vec!["Hello", "Bye"], cues(&r));
    assert_eq!(Some("en"), r.metadata.get(&*tcp::LANGUAGE));
}

// Java: SubtitleParserTest#testTextBeforeTimingIsNotAnId
#[test]
fn test_text_before_timing_is_not_an_id() {
    let srt = "1\n00:00:01,000 --> 00:00:02,000\nHello\n\
               00:00:03,000 --> 00:00:04,000\nBye\n";
    let r = parse(srt, Some("x.srt"), "UTF-8");
    assert_eq!(vec!["Hello", "Bye"], cues(&r));
    assert_not_contained("data-id=\"Hello\"", &r.xml);

    let vtt = "WEBVTT\n\n00:01.000 --> 00:02.000\nHello\n\
               00:03.000 --> 00:04.000\nBye\n";
    let r = parse(vtt, Some("x.vtt"), "UTF-8");
    assert_eq!(vec!["Hello", "Bye"], cues(&r));
    assert_not_contained("data-id", &r.xml);
}

// Java: SubtitleParserTest#testLineEndingsAndMagic
#[test]
fn test_line_endings_and_magic() {
    for eol in ["\n", "\r\n", "\r", "\r\r\n"] {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\none\n\n\
                   2\n00:00:03,000 --> 00:00:04,000\ntwo\n"
            .replace('\n', eol);
        let r = parse(&srt, None, "UTF-8");
        assert!(
            content_type(&r).starts_with("application/x-subrip"),
            "{eol:?}: {}",
            content_type(&r)
        );
        assert_eq!(vec!["one", "two"], cues(&r), "{eol:?}");

        let vtt = "WEBVTT\n\n00:01.000 --> 00:02.000\nuno\n".replace('\n', eol);
        let r = parse(&vtt, None, "UTF-8");
        assert!(
            content_type(&r).starts_with("text/vtt"),
            "{eol:?}: {}",
            content_type(&r)
        );
        assert_eq!(vec!["uno"], cues(&r), "{eol:?}");
    }
}

// Java: SubtitleParserTest#testVttMagic
#[test]
fn test_vtt_magic() {
    for header in [
        "WEBVTT\n",
        "WEBVTT\r\n",
        "WEBVTT - a title\nKind: captions\n",
        "WEBVTT\ttitle\r\n",
        "WEBVTT FILE\n",
    ] {
        let vtt = format!("{header}\n00:01.000 --> 00:02.000\nuno\n");
        for cs in ["UTF-8", "UTF-16LE", "UTF-16BE"] {
            for bom in ["", "\u{FEFF}"] {
                if bom.is_empty() && cs != "UTF-8" {
                    continue;
                }
                let r = parse(&format!("{bom}{vtt}"), None, cs);
                let ct = content_type(&r);
                assert!(
                    ct.starts_with("text/vtt"),
                    "{cs} bom={}: {ct}",
                    !bom.is_empty()
                );
                assert_eq!(vec!["uno"], cues(&r), "{cs} bom={}", !bom.is_empty());
            }
        }
    }
}

// Java: SubtitleParserTest#testNotVtt
#[test]
fn test_not_vtt() {
    let r = parse(
        "WEBVTTS are fun\n\n00:01.000 --> 00:02.000\nuno\n",
        None,
        "UTF-8",
    );
    assert!(
        content_type(&r).starts_with("text/plain"),
        "{}",
        content_type(&r)
    );
}

// Java: SubtitleParserTest#testBomAndLegacyCharset
#[test]
fn test_bom_and_legacy_charset() {
    let vtt = "\u{FEFF}WEBVTT\n\n00:01.000 --> 00:02.000\nnaïve café\n";
    assert_eq!(
        vec!["naïve café"],
        cues(&parse(vtt, Some("x.vtt"), "UTF-8"))
    );

    let srt = "1\n00:00:01,000 --> 00:00:02,000\n\
               Привет, как дела? Это проверка русских субтитров.\n\n\
               2\n00:00:03,000 --> 00:00:04,000\nВсё хорошо, спасибо большое.\n";
    let r = parse(srt, Some("x.srt"), "windows-1251");
    assert_eq!(
        vec![
            "Привет, как дела? Это проверка русских субтитров.",
            "Всё хорошо, спасибо большое."
        ],
        cues(&r)
    );
}

// Java: SubtitleParserTest#testLongLineIsSplitNotBuffered
#[test]
fn test_long_line_is_split_not_buffered() {
    let long_text = "a".repeat(MAX_LINE_CHARS * 3 + 5);
    let mut source = StringReader::new(&(long_text.clone() + "\nb"));
    let mut lines = LineReader::new(&mut source);
    let mut total = 0;
    let mut pieces = 0;
    let line = loop {
        match lines.next().unwrap() {
            Some(l) if l != "b" => {
                assert!(l.len() <= MAX_LINE_CHARS);
                total += l.len();
                pieces += 1;
            }
            other => break other,
        }
    };
    assert_eq!(long_text.len(), total);
    assert_eq!(4, pieces);
    assert_eq!(Some("b".to_string()), line);
    assert_eq!(None, lines.next().unwrap());
}

// Java: SubtitleParserTest#testNoCues
#[test]
fn test_no_cues() {
    let r = parse("WEBVTT\n\nSTYLE\n::cue {}\n", Some("x.vtt"), "UTF-8");
    assert!(cues(&r).is_empty());
    assert_not_contained("<div", &r.xml);
}
