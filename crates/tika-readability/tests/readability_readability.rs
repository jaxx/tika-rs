// SPDX-License-Identifier: Apache-2.0

//! Port of `ReadabilityTest.java`: upstream's API tests plus Java-side
//! behaviour. Conformance lives in `upstream_test_pages.rs`.

use regex::Regex;
use tika_jsoup::{self as jsoup, Document};
use tika_readability::readerable::is_node_visible;
use tika_readability::{
    Readability, ReadabilityOptions, is_probably_readerable, is_probably_readerable_with,
    resolve_url,
};

const LOREM: &str = "<p>Lorem ipsum dolor sit amet, consectetur adipiscing elit. Nunc mollis leo lacus, vitae semper nisl ullamcorper ut.</p>";

fn doc(html: &str) -> Document {
    jsoup::parse_with_base(html, "http://fakehost/test/page.html")
}

// Java: ReadabilityTest#testMaxElemsToParse
#[test]
fn test_max_elems_to_parse() {
    let mut d = doc("<html><div>yo</div></html>");
    let e = Readability::with_options(&mut d, &ReadabilityOptions::new().max_elems_to_parse(1))
        .parse()
        .unwrap_err();
    assert_eq!("Aborting parsing document; 4 elements found", e.to_string());
}

// Java: ReadabilityTest#testMaxTextScanned
#[test]
fn test_max_text_scanned() {
    // nesting makes every level re-read the text below it: ~100x the page's
    // own text here
    let nested = format!("<body>{}", format!("<section>{LOREM}").repeat(200));
    let mut d = doc(&nested);
    let e = Readability::with_options(
        &mut d,
        &ReadabilityOptions::new().max_text_scanned(1_000_000),
    )
    .parse()
    .unwrap_err();
    assert!(e.to_string().contains("1000000 characters"), "{e}");

    let mut d = doc(&format!("<body>{}", LOREM.repeat(200)));
    let options = ReadabilityOptions::new().max_text_scanned(1_000_000);
    let mut r = Readability::with_options(&mut d, &options);
    assert!(r.parse().unwrap().is_some());
    assert!(r.text_scanned() < 1_000_000);
}

// Java: ReadabilityTest#testCustomVideoRegex
#[test]
fn test_custom_video_regex() {
    let html = format!("{LOREM}<iframe src=\"https://mycustomdomain.com/some-embeds\"></iframe>");
    let expected = format!(
        "<div id=\"readability-page-1\" class=\"page\">{LOREM}<iframe src=\"https://mycustomdomain.com/some-embeds\"></iframe></div>"
    );
    let mut d = doc(&html);
    let a = Readability::with_options(
        &mut d,
        &ReadabilityOptions::new()
            .char_threshold(20)
            .allowed_video_regex(Regex::new(".*mycustomdomain.com.*").unwrap()),
    )
    .parse()
    .unwrap()
    .unwrap();
    assert_eq!(expected, a.content_html());

    let mut d = doc(&html);
    let a = Readability::with_options(&mut d, &ReadabilityOptions::new().char_threshold(20))
        .parse()
        .unwrap()
        .unwrap();
    assert!(!a.content_html().contains("iframe"));
}

// Java: ReadabilityTest#testKeepClasses
#[test]
fn test_keep_classes() {
    let html = format!("<div class=\"story\">{}</div>", LOREM.repeat(8));
    let mut d = doc(&html);
    let a = Readability::with_options(&mut d, &ReadabilityOptions::new().keep_classes(true))
        .parse()
        .unwrap()
        .unwrap();
    assert!(a.content_html().contains("story"));
    let mut d = doc(&html);
    let a = Readability::new(&mut d).parse().unwrap().unwrap();
    assert!(!a.content_html().contains("story"));
}

// Java: ReadabilityTest#testNothingReadable
#[test]
fn test_nothing_readable() {
    let mut d = doc("<html><body></body></html>");
    assert!(Readability::new(&mut d).parse().unwrap().is_none());
}

// Java: ReadabilityTest#testMalformedJsonLdIsIgnored
#[test]
fn test_malformed_json_ld_is_ignored() {
    let html = format!(
        "<html><head><title>A title that is long enough to keep</title>\
         <script type=\"application/ld+json\">{{\"@context\":\"https://schema.org\",\"@type\":\"NewsArticle\",\"name\":\"x\" </script>\
         <script type=\"application/ld+json\">[null]</script>\
         <script type=\"application/ld+json\">{{\"@context\":null,\"@type\":\"NewsArticle\"}}</script>\
         </head><body>{}</body></html>",
        LOREM.repeat(8)
    );
    let mut d = doc(&html);
    let a = Readability::new(&mut d).parse().unwrap().unwrap();
    assert_eq!(Some("A title that is long enough to keep"), a.title());
}

// Java: ReadabilityTest#testJsonLdMetadata
#[test]
fn test_json_ld_metadata() {
    let html = format!(
        "<html><head><title>Ignored | Site</title>\
         <script type=\"application/ld+json\">{{\"@context\":\"https://schema.org\",\"@type\":\"NewsArticle\",\
         \"headline\":\"JSON-LD headline\",\"author\":[{{\"name\":\"A\"}},{{\"name\":\"B\"}}],\
         \"publisher\":{{\"name\":\"Pub\"}},\"datePublished\":\"2020-01-02\"}}</script>\
         </head><body>{}</body></html>",
        LOREM.repeat(8)
    );
    let mut d = doc(&html);
    let a = Readability::new(&mut d).parse().unwrap().unwrap();
    assert_eq!(Some("JSON-LD headline"), a.title());
    assert_eq!(Some("A, B"), a.byline());
    assert_eq!(Some("Pub"), a.site_name());
    assert_eq!(Some("2020-01-02"), a.published_time());
}

// Java: ReadabilityTest#testReaderable
#[test]
fn test_readerable() {
    let very_small = "<html><p id=\"main\">hello there</p></html>".to_string();
    let small = format!(
        "<html><p id=\"main\">{}</p></html>",
        "hello there ".repeat(11)
    );
    let large = format!(
        "<html><p id=\"main\">{}</p></html>",
        "hello there ".repeat(12)
    );
    let very_large = format!(
        "<html><p id=\"main\">{}</p></html>",
        "hello there ".repeat(50)
    );

    assert!(!is_probably_readerable(&doc(&very_small)));
    assert!(!is_probably_readerable(&doc(&small)));
    assert!(!is_probably_readerable(&doc(&large)));
    assert!(is_probably_readerable(&doc(&very_large)));

    assert!(!is_probably_readerable_with(
        &doc(&very_small),
        120,
        0.0,
        &is_node_visible
    ));
    assert!(is_probably_readerable_with(
        &doc(&small),
        120,
        0.0,
        &is_node_visible
    ));
    assert!(!is_probably_readerable_with(
        &doc(&large),
        200,
        0.0,
        &is_node_visible
    ));
    assert!(is_probably_readerable_with(
        &doc(&very_large),
        200,
        0.0,
        &is_node_visible
    ));
}

// Java: ReadabilityTest#testResolveUrl
#[test]
fn test_resolve_url() {
    let base = Some("http://fakehost/test/page.html");
    let r = |rel: &str| resolve_url(base, rel);
    assert_eq!(Some("http://fakehost/test/a.html".into()), r("a.html"));
    assert_eq!(Some("http://fakehost/a.html".into()), r("../../a.html"));
    assert_eq!(Some("http://fakehost/test/page.html?q".into()), r("?q"));
    assert_eq!(Some("http://fakehost/test/page.html#f".into()), r("#f"));
    assert_eq!(Some("http://example.com/".into()), r("//EXAMPLE.com:80"));
    // empty path segments survive, unlike java.net.URI.normalize
    assert_eq!(
        Some("https://web.archive.org/web/1/http://a.b/c".into()),
        r("https://web.archive.org/web/1/http://a.b/c")
    );
    assert_eq!(
        Some("http://fakehost/test/a%20b%C3%A9".into()),
        r("a b\u{e9}")
    );
    assert_eq!(Some("file:///C:/x".into()), r("file:///C|/x"));
    assert_eq!(Some("mailto:a@b".into()), r("mailto:a@b"));
    assert_eq!(None, r("http://"));
}
