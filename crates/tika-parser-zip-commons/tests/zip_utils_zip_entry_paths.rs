// SPDX-License-Identifier: Apache-2.0

//! Port of `ZipEntryPathsTest`.

use tika_parser_zip_commons::zip_utils::zip_entry_paths;

fn resolve(from: &str, reference: &str) -> Option<String> {
    zip_entry_paths::resolve(Some(from), Some(reference))
}

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

// Java: ZipEntryPathsTest#testRelativeToTheEntry
#[test]
fn test_relative_to_the_entry() {
    assert_eq!(
        some("OEBPS/Text/ch1.xhtml"),
        resolve("OEBPS/content.opf", "Text/ch1.xhtml")
    );
    assert_eq!(
        some("OEBPS/Text/ch1.xhtml"),
        resolve("OEBPS/content.opf", "./Text/ch1.xhtml")
    );
    assert_eq!(
        some("Images/cover.jpg"),
        resolve("OEBPS/content.opf", "../Images/cover.jpg")
    );
    assert_eq!(some("ch1.xhtml"), resolve("content.opf", "ch1.xhtml"));
    assert_eq!(
        some("Metadata/thumbnail.png"),
        resolve("", "Metadata/thumbnail.png")
    );
}

// Java: ZipEntryPathsTest#testAbsolutePath
#[test]
fn test_absolute_path() {
    assert_eq!(
        some("Metadata/thumbnail.png"),
        resolve("", "/Metadata/thumbnail.png")
    );
    assert_eq!(
        some("Thumbnails/box.png"),
        resolve("3D/3dmodel.model", "/Thumbnails/box.png")
    );
}

// Java: ZipEntryPathsTest#testDecoding
#[test]
fn test_decoding() {
    assert_eq!(
        some("OEBPS/Text/c++ b.xhtml"),
        resolve("OEBPS/content.opf", "Text/c++%20b.xhtml")
    );
    assert_eq!(
        some("OEBPS/Text/Kapitel \u{e4}.xhtml"),
        resolve("OEBPS/content.opf", "Text/Kapitel%20%C3%A4.xhtml")
    );
    assert_eq!(
        some("OEBPS/Text/ch1.xhtml"),
        resolve("OEBPS/content.opf", "Text/ch1.xhtml#section2")
    );
}

// Java: ZipEntryPathsTest#testNotAValidUri
#[test]
fn test_not_a_valid_uri() {
    assert_eq!(
        some("OEBPS/Text/my chapter.xhtml"),
        resolve("OEBPS/content.opf", "Text/my chapter.xhtml")
    );
    assert_eq!(
        some("OEBPS/Text/100%.xhtml"),
        resolve("OEBPS/content.opf", "Text/100%.xhtml")
    );
    assert_eq!(
        some("My Book/Text/ch1.xhtml"),
        resolve("My Book/content.opf", "Text/ch1.xhtml")
    );
}

// Java: ZipEntryPathsTest#testLiteralBase
#[test]
fn test_literal_base() {
    assert_eq!(
        some("My%20Book/Text/ch1.xhtml"),
        resolve("My%20Book/content.opf", "Text/ch1.xhtml")
    );
    assert_eq!(
        some("OEBPS#1/Text/ch1.xhtml"),
        resolve("OEBPS#1/content.opf", "Text/ch1.xhtml")
    );
    assert_eq!(
        some("a?b/ch1.xhtml"),
        resolve("a?b/content.opf", "ch1.xhtml")
    );
}

// Java: ZipEntryPathsTest#testNoPath
#[test]
fn test_no_path() {
    assert_eq!(None, resolve("OEBPS/content.opf", ""));
    assert_eq!(None, resolve("OEBPS/content.opf", "#frag"));
    assert_eq!(None, resolve("OEBPS/content.opf", "?query"));
}

// Java: ZipEntryPathsTest#testOutsideThePackage
#[test]
fn test_outside_the_package() {
    assert_eq!(None, resolve("OEBPS/content.opf", "../../etc/passwd"));
    assert_eq!(None, resolve("", "../x"));
    assert_eq!(None, resolve("", "http://example.com/x.png"));
    assert_eq!(None, resolve("", "//example.com/x.png"));
    assert_eq!(None, resolve("", "file:///etc/passwd"));
    assert_eq!(None, zip_entry_paths::resolve(Some(""), None));
}
