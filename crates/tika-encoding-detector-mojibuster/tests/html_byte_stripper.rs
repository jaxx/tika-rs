// SPDX-License-Identifier: Apache-2.0

//! Port of `HtmlByteStripperTest`.

mod common;

use common::get_bytes;
use tika_encoding_detector_mojibuster::html_byte_stripper::{
    strip, strip_tags, strip_tags_and_entities,
};

struct Outcome {
    text: String,
    tag_count: usize,
    entity_count: usize,
}

fn strip_str(input: &str) -> Outcome {
    let src = input.as_bytes();
    let mut dst = vec![0u8; src.len()];
    let r = strip(src, &mut dst);
    Outcome {
        text: String::from_utf8(dst[..r.length].to_vec()).unwrap(),
        tag_count: r.tag_count,
        entity_count: r.entity_count,
    }
}

fn tag_count(src: &[u8]) -> usize {
    let mut dst = vec![0u8; src.len()];
    strip(src, &mut dst).tag_count
}

// Java: HtmlByteStripperTest#multiByteUnicodeIsNotTagStripped
#[test]
fn multi_byte_unicode_is_not_tag_stripped() {
    let html =
        "<html><head><title>商品</title></head><body><p>这是中文测试 with markup</p></body></html>";
    assert!(
        tag_count(&get_bytes(html, "UTF-8")) > 0,
        "UTF-8 tags should be recognized"
    );
    assert!(
        tag_count(&get_bytes(html, "GBK")) > 0,
        "GBK tags should be recognized"
    );
    for cs in ["UTF-16LE", "UTF-16BE", "UTF-32LE", "UTF-32BE"] {
        assert_eq!(
            0,
            tag_count(&get_bytes(html, cs)),
            "{cs} must not register tags"
        );
    }
}

// Java: HtmlByteStripperTest#stripTagsPreservesEntitiesForJunkDetection
#[test]
fn strip_tags_preserves_entities_for_junk_detection() {
    let src = b"<p>Copyright &#169; 2024 caf&eacute;</p>";
    let mut dst_a = vec![0u8; src.len()];
    let mut dst_b = vec![0u8; src.len()];
    let tags_only = strip_tags(src, &mut dst_a);
    let both = strip_tags_and_entities(src, &mut dst_b);
    assert_eq!(
        b"Copyright &#169; 2024 caf&eacute;",
        &dst_a[..tags_only.length]
    );
    assert_eq!(b"Copyright  2024 caf", &dst_b[..both.length]);
    // tags only does not enter the entity path
    assert_eq!(0, tags_only.entity_count);
    assert_eq!(2, both.entity_count);
}

fn check(input: &str, text: &str, entities: usize) -> Outcome {
    let r = strip_str(input);
    assert_eq!(text, r.text, "{input}");
    assert_eq!(entities, r.entity_count, "{input}");
    r
}

// Java: HtmlByteStripperTest#namedEntityIsStripped
#[test]
fn named_entity_is_stripped() {
    assert_eq!(0, check("hello &amp; world", "hello  world", 1).tag_count);
}

// Java: HtmlByteStripperTest#decimalNumericEntityIsStripped
#[test]
fn decimal_numeric_entity_is_stripped() {
    check("foo &#169; bar", "foo  bar", 1);
}

// Java: HtmlByteStripperTest#hexNumericEntityIsStripped
#[test]
fn hex_numeric_entity_is_stripped() {
    check("foo &#x00A9; bar", "foo  bar", 1);
}

// Java: HtmlByteStripperTest#hexNumericEntityUppercaseXIsStripped
#[test]
fn hex_numeric_entity_uppercase_x_is_stripped() {
    check("a&#XA9;b", "ab", 1);
}

// Java: HtmlByteStripperTest#ampersandFollowedByLetterWithoutSemicolonIsLiteral
#[test]
fn ampersand_followed_by_letter_without_semicolon_is_literal() {
    check("AT&T Inc", "AT&T Inc", 0);
}

// Java: HtmlByteStripperTest#ampersandFollowedByNonLetterIsLiteral
#[test]
fn ampersand_followed_by_non_letter_is_literal() {
    check("Q&A session", "Q&A session", 0);
}

// Java: HtmlByteStripperTest#ampersandFollowedBySpaceIsLiteral
#[test]
fn ampersand_followed_by_space_is_literal() {
    check("a & b", "a & b", 0);
}

// Java: HtmlByteStripperTest#ampersandAtEndOfInputIsLiteral
#[test]
fn ampersand_at_end_of_input_is_literal() {
    check("end&", "end&", 0);
}

// Java: HtmlByteStripperTest#unclosedEntityNameAtEndOfInputIsLiteral
#[test]
fn unclosed_entity_name_at_end_of_input_is_literal() {
    check("end&foo", "end&foo", 0);
}

// Java: HtmlByteStripperTest#unclosedNumericEntityAtEndOfInputIsLiteral
#[test]
fn unclosed_numeric_entity_at_end_of_input_is_literal() {
    check("end&#123", "end&#123", 0);
}

// Java: HtmlByteStripperTest#entityExceedingLengthCapIsLiteral
#[test]
fn entity_exceeding_length_cap_is_literal() {
    // longer than the 16-byte cap: all of it stays text
    check(
        "x&CounterClockwiseContourIntegral;y",
        "x&CounterClockwiseContourIntegral;y",
        0,
    );
}

// Java: HtmlByteStripperTest#adjacentEntitiesAreAllStripped
#[test]
fn adjacent_entities_are_all_stripped() {
    check("&amp;&amp;&amp;", "", 3);
}

// Java: HtmlByteStripperTest#ampersandCascadingIntoTagWorks
#[test]
fn ampersand_cascading_into_tag_works() {
    assert_eq!(1, check("a&foo<b>c", "a&fooc", 0).tag_count);
}

// Java: HtmlByteStripperTest#ampersandCascadingIntoAnotherEntity
#[test]
fn ampersand_cascading_into_another_entity() {
    check("a&!&amp;b", "a&!b", 1);
}

// Java: HtmlByteStripperTest#tagWithEntityInBodyStripsBoth
#[test]
fn tag_with_entity_in_body_strips_both() {
    assert_eq!(
        2,
        check("<p>hello&nbsp;world</p>", "helloworld", 1).tag_count
    );
}

// Java: HtmlByteStripperTest#plainTextNoMarkup
#[test]
fn plain_text_no_markup() {
    let text = "just plain text, no markup at all";
    assert_eq!(0, check(text, text, 0).tag_count);
}

// Java: HtmlByteStripperTest#emptyEntityIsLiteral
#[test]
fn empty_entity_is_literal() {
    check("a&;b", "a&;b", 0);
}

// Java: HtmlByteStripperTest#numericEmptyBodyIsLiteral
#[test]
fn numeric_empty_body_is_literal() {
    check("a&#;b", "a&#;b", 0);
}
