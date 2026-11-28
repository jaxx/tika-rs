// SPDX-License-Identifier: Apache-2.0

//! `RegexUtilsTest`.

use tika_core::utils::regex_utils::extract_links;

// Java: RegexUtilsTest#testExtractLinksNone
#[test]
fn test_extract_links_none() {
    assert!(extract_links(None).is_empty());
    assert!(extract_links(Some("")).is_empty());
    assert!(extract_links(Some("Test with no links What about www.google.com")).is_empty());
}

// Java: RegexUtilsTest#testExtractLinksHttp
#[test]
fn test_extract_links_http() {
    let links = extract_links(Some(
        "Test with http://www.nutch.org/index.html is it found? \
         What about www.google.com at http://www.google.de \
         A longer URL could be http://www.sybit.com/solutions/portals.html",
    ));
    assert_eq!(
        vec![
            "http://www.nutch.org/index.html",
            "http://www.google.de",
            "http://www.sybit.com/solutions/portals.html",
        ],
        links,
        "Wrong URL"
    );
}

// Java: RegexUtilsTest#testExtractLinksFtp
#[test]
fn test_extract_links_ftp() {
    let links = extract_links(Some(
        "Test with ftp://www.nutch.org is it found? What about www.google.com at \
         ftp://www.google.de",
    ));
    assert_eq!(vec!["ftp://www.nutch.org", "ftp://www.google.de"], links);
}

#[test]
fn fragments_and_escapes() {
    // a fragment may hold a dot, so the sentence's full stop is kept, as in Java
    assert_eq!(
        vec!["mailto:someone@example.com", "HTTPS://x.org/a%20b#Part-2."],
        extract_links(Some(
            "write to mailto:someone@example.com or see HTTPS://x.org/a%20b#Part-2."
        ))
    );
}
