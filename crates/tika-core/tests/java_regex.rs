// SPDX-License-Identifier: Apache-2.0

//! Tests for `java::regex`. No Java counterpart: these pin
//! `java.util.regex` behaviour (JDK 21) over ISO-8859-1 text where Rust's
//! engines differ.

use tika_core::java::regex::{
    CASE_INSENSITIVE, COMMENTS, DOTALL, Latin1Regex, Latin1Text, MULTILINE, UNICODE_CASE,
    UNICODE_CHARACTER_CLASS, UNIX_LINES,
};

fn looking_at(pattern: &str, flags: u32, text: &[u8]) -> bool {
    let re = Latin1Regex::compile(pattern, flags).unwrap_or_else(|e| panic!("{e}"));
    let t = Latin1Text::new(text);
    re.looking_at(&t, 0, t.len())
}

fn yes(pattern: &str, text: &[u8]) {
    assert!(looking_at(pattern, 0, text), "{pattern:?} on {text:?}");
}

fn no(pattern: &str, text: &[u8]) {
    assert!(!looking_at(pattern, 0, text), "{pattern:?} on {text:?}");
}

#[test]
fn predefined_classes_are_ascii() {
    yes(r"\s", b" ");
    no(r"\s", b"\xA0");
    no(r"\s", b"\x85");
    yes(r"\S", b"\xA0");
    no(r"\w", b"\xE9");
    no(r"\d", b"\xB2");
    yes(r"\h", b"\xA0");
    yes(r"\v", b"\x85");
    assert!(looking_at(r"\w", UNICODE_CHARACTER_CLASS, b"\xE9"));
    assert!(looking_at(r"(?U)\s", 0, b"\xA0"));
}

#[test]
fn dot_and_line_terminators() {
    no(r".", b"\n");
    no(r".", b"\r");
    no(r".", b"\x85");
    yes(r".", b"\x0B");
    assert!(looking_at(r".", DOTALL, b"\x85"));
    assert!(looking_at(r".", UNIX_LINES, b"\r"));
    yes(r"(?s).", b"\n");
    yes(r"(?s:.)\n", b"\n\n");
}

#[test]
fn case_insensitivity_is_ascii_unless_unicode_case() {
    assert!(looking_at("abc", CASE_INSENSITIVE, b"ABC"));
    no(r"(?i)\xE0", b"\xC0");
    yes(r"(?iu)\xE0", b"\xC0");
    no(r"(?i)[\xE0-\xE5]", b"\xC0");
    yes(r"(?iu)[\xE0-\xE5]", b"\xC0");
    yes(r"(?i)[^a]", b"\xE1");
    no(r"(?i)[^a]", b"A");
    yes(r"(?i)(a)\1", b"aA");
    assert!(looking_at(
        r"\xE9",
        CASE_INSENSITIVE | UNICODE_CASE,
        b"\xC9"
    ));
    yes(r"(?i:a)b", b"Ab");
    no(r"(?i:a)b", b"AB");
}

#[test]
fn dollar_follows_java() {
    yes(r"a$", b"a");
    yes(r"a$", b"a\n");
    yes(r"a$", b"a\r\n");
    yes(r"a$", b"a\x85");
    no(r"a$", b"a\nb");
    no(r"a\r$", b"a\r\n"); // never between \r and \n
    yes(r"a$\n", b"a\n");
    yes(r"(?m)a$\nb", b"a\nb");
    assert!(looking_at(r"a$", UNIX_LINES, b"a\n"));
    assert!(!looking_at(r"a$", UNIX_LINES, b"a\r"));
    yes(r"a\Z", b"a\r\n");
    no(r"a\z", b"a\n");
}

#[test]
fn caret_follows_java() {
    yes(r"^a", b"a");
    no(r"x^a", b"xa");
    yes(r"(?m)x\n^a", b"x\na");
    yes(r"(?m)x\r^a", b"x\ra");
    no(r"(?m)x\r^\n", b"x\r\n"); // not between \r and \n
    no(r"(?m)x\n^", b"x\n"); // never at the end of input
    yes(r"(?m)x\x85^a", b"x\x85a");
}

#[test]
fn word_boundaries_are_ascii() {
    yes(r"a\b", b"a ");
    yes(r"a\b", b"a\xE9"); // \xE9 is not an ASCII word char
    no(r"a\B", b"a\xE9");
    no(r"(?U)a\b", b"a\xE9");
    yes(r"\bgraph\b", b"graph ");
}

#[test]
fn constructs_from_tika_mimetypes() {
    // atomic group, bounded variable lookbehind, backreference, lookahead
    no(r"(?>a+)a", b"aaa");
    yes(r"(?s).{2}(?<=[\x00][^\x00]{0,10})[A-Z]", b"\x00bC");
    no(r"(?s).{2}(?<=[\x00][^\x00]{0,10})[A-Z]", b"abC");
    yes(r"(?s)^([\x05-\x0F])..\1", b"\x07ab\x07");
    no(r"(?s)^([\x05-\x0F])..\1", b"\x07ab\x08");
    yes(r"\x30(?!.{0,4}?\x31)", b"0abcde1");
    no(r"\x30(?!.{0,4}?\x31)", b"0ab1");
    yes(r"JAVA PROFILE \d\.\d\.\d\u0000", b"JAVA PROFILE 1.0.2\x00");
    yes(r"[\x72|\x33]", b"|");
    yes(r"(?i)<html[\s>]", b"<HTML>");
    yes(r"\xFF[\xE3\xF2-\xF7\xFA-\xFD\xFF]", b"\xFF\xF5");
    no(r"\xFF[\xE3\xF2-\xF7\xFA-\xFD\xFF]", b"\xFF\xF8");
}

#[test]
fn escapes() {
    yes(r"\0101\x41\x{41}A\cA\t", b"AAAA\x01\t");
    yes(r"\Q.*\E", b".*");
    no(r"\Q.*\E", b"ab");
    yes(r"\e\a\f", b"\x1B\x07\x0C");
    yes(r"\R", b"\r\n");
    yes(r"\R\n", b"\r\n"); // \R backtracks to the \r alone
    assert!(Latin1Regex::compile(r"\y", 0).is_err());
    assert!(Latin1Regex::compile(r"\X", 0).is_err());
}

#[test]
fn classes() {
    yes(r"[a-z&&[^aeiou]]", b"b");
    no(r"[a-z&&[^aeiou]]", b"a");
    yes(r"[]a]", b"]");
    yes(r"[a-]", b"-");
    yes(r"[^\x00-\x7F]", b"\x80");
    yes(r"[\x7E-\x81]", b"\x80");
    no(r"[\x{100}-\x{10FFFF}]", b"\x80");
    yes(r"\p{L}", b"\xE9");
    no(r"\p{Alpha}", b"\xE9");
    yes(r"\p{IsLatin}", b"\xE9");
    yes(r"\p{InLatin-1Supplement}", b"\xE9");
    yes(r"\p{javaLowerCase}", b"\xE9");
    yes(r"\P{Digit}", b"x");
    yes(r"\pL", b"x");
    assert!(Latin1Regex::compile(r"\p{NoSuchThing}", 0).is_err());
    assert!(Latin1Regex::compile(r"[z-a]", 0).is_err());
    assert!(Latin1Regex::compile(r"[a", 0).is_err());
}

#[test]
fn groups_flags_and_syntax() {
    assert!(looking_at("a b # comment\n c", COMMENTS, b"abc"));
    yes(r"(?<year>\d{4})-\k<year>", b"2024-2024");
    yes(r"(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)\10", b"abcdefghijj");
    yes(r"(a)\11", b"aa1"); // only one group: \1 then a literal 1
    no(r"(a)|\2", b"b"); // a missing group never matches
    yes(r"a{2,3}+b", b"aaab");
    yes(r"(?m-s:a.)", b"ab");
    assert!(Latin1Regex::compile(r"a{x}", 0).is_err());
    assert!(Latin1Regex::compile(r"(a", 0).is_err());
    assert!(Latin1Regex::compile(r"a)", 0).is_err());
    assert!(looking_at(r"(?i)x", MULTILINE, b"X"));
}

#[test]
fn regions_are_opaque_and_anchoring() {
    let re = Latin1Regex::compile(r"^b(?<!a)", 0).unwrap();
    let t = Latin1Text::new(b"ab");
    assert!(
        re.looking_at(&t, 1, 2),
        "^ matches at the region start; lookbehind cannot see 'a'"
    );
    let re = Latin1Regex::compile(r"b$", 0).unwrap();
    let t = Latin1Text::new(b"abc");
    assert!(re.looking_at(&t, 1, 2), "$ matches at the region end");
    assert!(!re.looking_at(&t, 1, 3));
}
