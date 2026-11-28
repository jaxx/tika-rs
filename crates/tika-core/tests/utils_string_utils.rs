// SPDX-License-Identifier: Apache-2.0

//! `StringUtils` (no Java test class): the examples in its javadoc.

use tika_core::utils::string_utils::{
    PAD_LIMIT, is_blank, is_empty, join_with, left_pad, left_pad_char, repeat, repeat_char,
};

fn s(v: &str) -> Option<String> {
    Some(v.to_string())
}

#[test]
fn empty_and_blank() {
    assert!(is_empty(None));
    assert!(is_empty(Some("")));
    assert!(!is_empty(Some(" ")));
    assert!(is_blank(None));
    assert!(is_blank(Some(" \t\n")));
    assert!(
        is_blank(Some("\u{2003}")),
        "Java isBlank: Character.isWhitespace"
    );
    assert!(
        !is_blank(Some("\u{a0}")),
        "a no-break space is not whitespace"
    );
    assert!(!is_blank(Some(" a ")));
}

#[test]
fn left_pad_javadoc() {
    assert_eq!(None, left_pad(None, 3, Some("z")));
    assert_eq!(s("zzz"), left_pad(Some(""), 3, Some("z")));
    assert_eq!(s("bat"), left_pad(Some("bat"), 3, Some("yz")));
    assert_eq!(s("yzbat"), left_pad(Some("bat"), 5, Some("yz")));
    assert_eq!(s("yzyzybat"), left_pad(Some("bat"), 8, Some("yz")));
    assert_eq!(s("bat"), left_pad(Some("bat"), 1, Some("yz")));
    assert_eq!(s("bat"), left_pad(Some("bat"), -1, Some("yz")));
    assert_eq!(s("  bat"), left_pad(Some("bat"), 5, None));
    assert_eq!(s("  bat"), left_pad(Some("bat"), 5, Some("")));
    assert_eq!(s("ybat"), left_pad(Some("bat"), 4, Some("yz")));
    // lengths are UTF-16 units
    assert_eq!(s("x\u{1F600}"), left_pad(Some("\u{1F600}"), 3, Some("x")));
}

#[test]
fn left_pad_char_javadoc() {
    assert_eq!(None, left_pad_char(None, 3, 'z'));
    assert_eq!(s("zzbat"), left_pad_char(Some("bat"), 5, 'z'));
    assert_eq!(s("bat"), left_pad_char(Some("bat"), 2, 'z'));
    // past PAD_LIMIT it goes through the String overload; same result
    let long = left_pad_char(Some("a"), PAD_LIMIT + 5, '0').unwrap();
    assert_eq!((PAD_LIMIT + 5) as usize, long.len());
    assert!(long.starts_with("0000") && long.ends_with("0a"));
}

#[test]
fn repeat_javadoc() {
    assert_eq!("", repeat_char('e', 0));
    assert_eq!("eee", repeat_char('e', 3));
    assert_eq!("", repeat_char('e', -2));
    assert_eq!(None, repeat(None, 2));
    assert_eq!(s(""), repeat(Some(""), 0));
    assert_eq!(s(""), repeat(Some(""), 2));
    assert_eq!(s("aaa"), repeat(Some("a"), 3));
    assert_eq!(s("abab"), repeat(Some("ab"), 2));
    assert_eq!(s(""), repeat(Some("a"), -2));
    assert_eq!(s("abcabc"), repeat(Some("abc"), 2));
}

#[test]
fn join() {
    let none: [&str; 0] = [];
    assert_eq!("", join_with(", ", &none));
    assert_eq!("a", join_with(", ", &["a"]));
    assert_eq!("a, , b", join_with(", ", &["a", "", "b"]));
    assert_eq!("ab", join_with("", &["a".to_string(), "b".to_string()]));
}
