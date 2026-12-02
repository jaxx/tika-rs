// SPDX-License-Identifier: Apache-2.0

//! Port of `HtmlContentCleanerTest`.

use tika_ml_junkdetect::html_content_cleaner::{clean, expand_html_entities};

// Java: HtmlContentCleanerTest#numericReferences
/// Numeric references decode as a browser does (WHATWG numeric character
/// reference end state).
#[test]
fn numeric_references() {
    for (input, expected) in [
        ("&#150;", "–"),
        ("&#x96;", "–"),
        ("&#X92;", "’"),
        ("&#128;", "€"),
        ("&#159;", "Ÿ"),
        ("&#129;", "\u{81}"),
        ("&#x9D;", "\u{9D}"),
        ("&#0;", "\u{FFFD}"),
        ("&#x0;", "\u{FFFD}"),
        ("&#xD800;", "\u{FFFD}"),
        ("&#57343;", "\u{FFFD}"),
        ("&#1114112;", "\u{FFFD}"),
        ("&#99999999999999;", "\u{FFFD}"),
        ("&#x10FFFF;", "\u{10FFFF}"),
        ("&#0000065;", "A"),
        ("&#36;", "$"),
        ("&#92;", "\\"),
        ("&#169;", "©"),
        ("&#xe600;", "\u{E600}"),
    ] {
        assert_eq!(expected, expand_html_entities(input), "{input}");
    }
}

// Java: HtmlContentCleanerTest#expansionIsNeverReadAgain
#[test]
fn expansion_is_never_read_again() {
    assert_eq!("&#x41;", expand_html_entities("&#38;#x41;"));
    assert_eq!("&amp;", expand_html_entities("&amp;amp;"));
    assert_eq!("&#169;", expand_html_entities("&#x26;#169;"));
}

// Java: HtmlContentCleanerTest#cleanedPageShowsWhatABrowserShows
#[test]
fn cleaned_page_shows_what_a_browser_shows() {
    assert_eq!(
        "price – €5 “ok”",
        clean("<p>price &#150; &#128;5 &#147;ok&#148;</p>").trim()
    );
}
