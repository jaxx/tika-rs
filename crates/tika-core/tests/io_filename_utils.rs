// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/FilenameUtilsTest.java`
//! n/a: `normalizeWithNull`. Extra: a table of edge cases whose expectations
//! were produced by running Tika 4 (commons-io 2.22.0, Linux) on them.

use std::path::{Path, PathBuf};

use tika_core::io::filename_utils;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};

// Java: FilenameUtilsTest#normalizeNothingTodo
#[test]
fn normalize_nothing_todo() {
    assert_eq!("test.zip", filename_utils::normalize("test.zip"));
}

// Java: FilenameUtilsTest#normalizeWithReservedChar
#[test]
fn normalize_with_reserved_char() {
    for (name, expected) in [
        ("test?.txt", "test%3F.txt"),
        ("?test.txt", "%3Ftest.txt"),
        ("test.txt?", "test.txt%3F"),
        ("?test?txt?", "%3Ftest%3Ftxt%3F"),
    ] {
        assert_eq!(expected, filename_utils::normalize(name));
    }
}

// Java: FilenameUtilsTest#normalizeWithReservedChars
#[test]
fn normalize_with_reserved_chars() {
    assert_eq!(
        "%3Fa/b%0Ac%09d%0De%2Af\\g%3Ah%3Ci%3Ej.txt%7C",
        filename_utils::normalize("?a/b\nc\td\re*f\\g:h<i>j.txt|")
    );
}

// Java: FilenameUtilsTest#normalizeWithNotPrintableChars
#[test]
fn normalize_with_not_printable_chars() {
    let mut name: String = (0u8..16).map(char::from).collect();
    name.push('.');
    name.extend((16u8..32).map(char::from));
    assert_eq!(
        "%00%01%02%03%04%05%06%07%08%09%0A%0B%0C%0D%0E%0F.\
         %10%11%12%13%14%15%16%17%18%19%1A%1B%1C%1D%1E%1F",
        filename_utils::normalize(&name)
    );
}

// Java: FilenameUtilsTest#testGetName
#[test]
fn test_get_name() {
    for (expected, path) in [
        ("quick.ppt", "C:\\the\\quick.ppt"),
        ("quick.ppt", "/the/quick.ppt"),
        ("", "/the/quick/"),
        ("", "~/the/quick////\\\\//"),
        ("~~quick", "~~quick"),
        ("quick.ppt", "quick.ppt"),
        ("", "////"),
        ("", "C:////"),
        ("", ".."),
        ("quick", "C:////../the/D:/quick"),
        ("file.ppt", "path:to:file.ppt"),
        ("HW.txt", "_1457338542/HW.txt"),
    ] {
        assert_eq!(expected, filename_utils::get_name(path), "{path}");
    }
}

// Java: FilenameUtilsTest#testResolveWithin
#[test]
fn test_resolve_within() {
    let dir: PathBuf = ["base", "isa"].iter().collect();
    let under = |parts: &[&str]| parts.iter().collect::<PathBuf>();
    assert_eq!(
        under(&["base", "isa", "a_assay.txt"]),
        filename_utils::resolve_within(&dir, "a_assay.txt").unwrap()
    );
    assert_eq!(
        under(&["base", "isa", "sub", "a_assay.txt"]),
        filename_utils::resolve_within(&dir, "sub/a_assay.txt").unwrap()
    );
    // resolving the directory itself stays within it
    assert_eq!(dir, filename_utils::resolve_within(&dir, ".").unwrap());
    // names that resolve out of dir are rejected
    for name in [
        "../outside.txt",
        "../../outside.txt",
        "sub/../../outside.txt",
    ] {
        assert!(
            filename_utils::resolve_within(&dir, name).is_err(),
            "{name}"
        );
    }
    // element-wise (not string-prefix) containment
    assert!(filename_utils::resolve_within(Path::new("a/b"), "../bc").is_err());
}

// Java: FilenameUtilsTest#testExtension
#[test]
fn test_extension() {
    assert_eq!(
        ".pdf",
        filename_utils::get_suffix_from_path("blah/blah/or/something.pdf")
    );
    assert_eq!(
        "",
        filename_utils::get_suffix_from_path("blah \" blaoh .5\"")
    );
}

// ---- extra (not in Java) ----

#[test]
fn suffix_pattern_is_ascii_and_java_anchored() {
    // Java (?i) without UNICODE_CASE: the Kelvin sign is not a letter
    assert_eq!("", filename_utils::get_suffix_from_path("a.\u{212A}"));
    assert_eq!(".PDF", filename_utils::get_suffix_from_path("a.PDF"));
    // Java \Z matches before a final line terminator
    assert_eq!(".ab\n", filename_utils::get_suffix_from_path("x.ab\n"));
    assert_eq!("", filename_utils::get_suffix_from_path("x.abcdef"));
}

/// Compares an expected `Option<&str>` with an `Option<String>`.
macro_rules! check {
    ($expected:expr, $actual:expr $(,)?) => {
        assert_eq!($expected, $actual.as_deref())
    };
}

fn metadata(name: Option<&str>, content_type: Option<&str>) -> Metadata {
    let mut m = Metadata::new();
    if let Some(name) = name {
        m.set(&tika_core_properties::RESOURCE_NAME_KEY, name);
        m.set(&tika_core_properties::EMBEDDED_RESOURCE_PATH, name);
    }
    if let Some(t) = content_type {
        m.set(&http_headers::CONTENT_TYPE, t);
    }
    m
}

fn sanitize_filename(name: Option<&str>) -> Option<String> {
    filename_utils::get_sanitized_embedded_file_name(&metadata(name, None), ".bin", 50)
}

fn sanitize_filename_typed(name: &str, mime_type: &str) -> Option<String> {
    filename_utils::get_sanitized_embedded_file_name(
        &metadata(Some(name), Some(mime_type)),
        ".bin",
        50,
    )
}

fn sanitize_path(name: Option<&str>) -> Option<String> {
    filename_utils::get_sanitized_embedded_file_path(&metadata(name, None), ".bin", 50)
}

fn sanitize_path_typed(name: &str, mime_type: &str) -> Option<String> {
    filename_utils::get_sanitized_embedded_file_path(
        &metadata(Some(name), Some(mime_type)),
        ".bin",
        50,
    )
}

// Java: FilenameUtilsTest#testEmbeddedFileNames
#[test]
fn test_embedded_file_names() {
    let n = "the quick brown fox.docx";
    check!(Some(n), sanitize_filename(Some(n)));
    check!(
        Some(n),
        sanitize_filename_typed(
            &n[..n.len() - 5],
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        )
    );

    check!(
        Some(n),
        sanitize_filename(Some("the quick\u{0}brown fox.docx"))
    );
    check!(
        Some(n),
        sanitize_filename_typed(
            &n[..n.len() - 5],
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        )
    );

    check!(
        Some("the quick brown fox.bin"),
        sanitize_filename(Some(&n[..n.len() - 5]))
    );
    check!(
        Some("brown fox.docx"),
        sanitize_filename(Some("the quick..\\brown fox.docx"))
    );
    check!(
        Some("brown fox.docx"),
        sanitize_filename(Some("the quick..\\/\\/\\brown fox.docx"))
    );
    check!(
        Some("brown fox.docx"),
        sanitize_filename(Some("the quick../brown fox.docx"))
    );
    check!(
        Some("_brown fox.docx"),
        sanitize_filename(Some("the quick../..brown fox.docx"))
    );
    check!(
        Some("brown_ fox.docx"),
        sanitize_filename(Some("the quick../brown.. fox.docx"))
    );
    check!(
        Some("brown_. fox.docx"),
        sanitize_filename(Some("the quick../brown... fox.docx"))
    );
    check!(
        Some("brown_ fox.docx"),
        sanitize_filename(Some("the quick../brown.... fox.docx"))
    );
    check!(
        Some("_brown fox.docx"),
        sanitize_filename(Some("...brown fox.docx"))
    );
    check!(
        Some("_brown fox.docx"),
        sanitize_filename(Some("....brown fox.docx"))
    );
    check!(
        Some("_brown fox.docx"),
        sanitize_filename(Some(".brown fox.docx"))
    );
    check!(
        Some("abcdefghijklmnopqrstuvwxyz_abcdefghijklmno....docx"),
        sanitize_filename(Some(
            "abcdefghijklmnopqrstuvwxyz_abcdefghijklmnopqrstuvwxyz_abcdefghijklmnopqrstuvwxyz.docx"
        ))
    );

    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_filename(Some("C:\\the quick brown fox.xlsx"))
    );
    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_filename(Some("/the quick brown fox.xlsx"))
    );
    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_filename(Some("~/the quick brown fox.xlsx"))
    );
    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_filename(Some("https://the quick brown fox.xlsx"))
    );
    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_filename(Some("https://tika.apache.org/the quick brown fox.xlsx"))
    );
    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_filename(Some("file:///tika.apache.org/the quick brown fox.xlsx"))
    );

    check!(
        Some("brown fox.xlsx"),
        sanitize_filename(Some("a:/the quick:brown fox.xlsx"))
    );
    check!(
        Some("_the quick brown fox.xlsx"),
        sanitize_filename(Some("C:\\a/b/c/..the quick brown fox.xlsx"))
    );
    check!(
        Some("_the quick brown fox.xlsx"),
        sanitize_filename(Some("~/a/b/c/.the quick brown fox.xlsx"))
    );
    check!(
        Some("the quick%3Ebrown fox.xlsx"),
        sanitize_filename(Some("the quick>brown fox.xlsx"))
    );
    check!(
        Some("the quick%22brown fox.xlsx"),
        sanitize_filename(Some("the quick\"brown fox.xlsx"))
    );
    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_filename(Some("\"the quick brown fox.xlsx\""))
    );

    check!(
        Some("_.docx"),
        sanitize_filename(Some("..................docx"))
    );
    check!(Some("_.docx"), sanitize_filename(Some("..docx")));
    check!(None, sanitize_filename(Some(".docx")));
    check!(None, sanitize_filename(Some("")));
    check!(None, sanitize_filename(None));
    check!(None, sanitize_filename(Some("/")));
    check!(None, sanitize_filename(Some("~/")));
    check!(None, sanitize_filename(Some("C:")));
    check!(None, sanitize_filename(Some("C:/")));
    check!(None, sanitize_filename(Some("C:\\")));
}

// Java: FilenameUtilsTest#testEmbeddedFilePaths
#[test]
fn test_embedded_file_paths() {
    let n = "the quick brown fox.docx";
    check!(Some(n), sanitize_path(Some(n)));
    check!(
        Some(n),
        sanitize_path_typed(
            &n[..n.len() - 5],
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        )
    );
    check!(
        Some(n),
        sanitize_filename(Some("the quick\u{0}brown fox.docx"))
    );

    check!(
        Some("the quick brown fox.bin"),
        sanitize_path(Some(&n[..n.len() - 5]))
    );
    check!(
        Some("the quick/brown fox.docx"),
        sanitize_path(Some("the quick..\\brown fox.docx"))
    );
    check!(
        Some("the quick/brown fox.docx"),
        sanitize_path(Some("the quick..\\/\\/\\brown fox.docx"))
    );
    check!(
        Some("the quick/brown fox.docx"),
        sanitize_path(Some("the quick../brown fox.docx"))
    );
    check!(
        Some("the quick/_brown fox.docx"),
        sanitize_path(Some("the quick../..brown fox.docx"))
    );
    check!(
        Some("the quick/brown. fox.docx"),
        sanitize_path(Some("the quick../brown.. fox.docx"))
    );
    check!(
        Some("the quick/brown. fox.docx"),
        sanitize_path(Some("the quick../brown... fox.docx"))
    );
    check!(
        Some("the quick/brown. fox.docx"),
        sanitize_path(Some("the quick../brown.... fox.docx"))
    );
    check!(
        Some("_brown fox.docx"),
        sanitize_path(Some("...brown fox.docx"))
    );
    check!(
        Some("_brown fox.docx"),
        sanitize_path(Some("....brown fox.docx"))
    );
    check!(
        Some("_brown fox.docx"),
        sanitize_path(Some(".brown fox.docx"))
    );
    check!(
        Some("abcdefghijklmnopqrstuvwxyz_abcdefghijklmno....docx"),
        sanitize_path(Some(
            "abcdefghijklmnopqrstuvwxyz_abcdefghijklmnopqrstuvwxyz_abcdefghijklmnopqrstuvwxyz.docx"
        ))
    );

    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_path(Some("C:\\the quick brown fox.xlsx"))
    );
    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_path(Some("/the quick brown fox.xlsx"))
    );
    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_path(Some("~/the quick brown fox.xlsx"))
    );
    check!(
        Some("the quick brown fox.xlsx"),
        sanitize_path(Some("https://the quick brown fox.xlsx"))
    );
    check!(
        Some("tika.apache.org/the quick brown fox.xlsx"),
        sanitize_path(Some("https://tika.apache.org/the quick brown fox.xlsx"))
    );
    check!(
        Some("tika.apache.org/the quick brown fox.xlsx"),
        sanitize_path(Some("file:///tika.apache.org/the quick brown fox.xlsx"))
    );

    check!(
        Some("the quick/brown fox.xlsx"),
        sanitize_path(Some("a:/the quick:brown fox.xlsx"))
    );
    check!(
        Some("a/b/c/_the quick brown fox.xlsx"),
        sanitize_path(Some("C:\\a/b/c/..the quick brown fox.xlsx"))
    );
    check!(
        Some("a/b/c/_the quick brown fox.xlsx"),
        sanitize_path(Some("~/a/b/c/.the quick brown fox.xlsx"))
    );

    check!(Some(".docx"), sanitize_path(Some("..................docx")));
    check!(Some(".docx"), sanitize_path(Some("..docx")));
    check!(Some(".docx"), sanitize_path(Some(".docx")));
    check!(None, sanitize_path(Some("")));
    check!(None, sanitize_path(None));
    check!(None, sanitize_path(Some("/")));
    check!(None, sanitize_path(Some("~/")));
    check!(None, sanitize_path(Some("C:")));
    check!(None, sanitize_path(Some("C:/")));
    check!(None, sanitize_path(Some("C:\\")));
}

// Java: FilenameUtilsTest#testCalculateExtensionUnknownValue
#[test]
fn test_calculate_extension_unknown_value() {
    assert_eq!(
        ".pdf",
        filename_utils::calculate_extension(
            &metadata(
                Some("the quick brown fox"),
                Some("application/x-tika-unknown")
            ),
            ".pdf"
        )
    );
}

/// `Ok` result or the Java exception message (a panic here).
type Outcome = Result<Option<&'static str>, &'static str>;

const NAMES: &[(&str, Outcome, Outcome)] = &[
    (
        "the quick brown fox.docx",
        Ok(Some("the quick brown fox.docx")),
        Ok(Some("the quick brown fox.docx")),
    ),
    (
        "the quick\u{0}brown fox.docx",
        Ok(Some("the quick brown fox.docx")),
        Ok(Some("the quick brown fox.docx")),
    ),
    (
        "the quick brown fox",
        Ok(Some("the quick brown fox.bin")),
        Ok(Some("the quick brown fox.bin")),
    ),
    (
        "the quick..\\brown fox.docx",
        Ok(Some("brown fox.docx")),
        Ok(Some("the quick/brown fox.docx")),
    ),
    (
        "the quick../..brown fox.docx",
        Ok(Some("_brown fox.docx")),
        Ok(Some("the quick/_brown fox.docx")),
    ),
    (
        "the quick../brown... fox.docx",
        Ok(Some("brown_. fox.docx")),
        Ok(Some("the quick/brown. fox.docx")),
    ),
    (
        "....brown fox.docx",
        Ok(Some("_brown fox.docx")),
        Ok(Some("_brown fox.docx")),
    ),
    (
        "C:\\the quick brown fox.xlsx",
        Ok(Some("the quick brown fox.xlsx")),
        Ok(Some("the quick brown fox.xlsx")),
    ),
    (
        "~/the quick brown fox.xlsx",
        Ok(Some("the quick brown fox.xlsx")),
        Ok(Some("the quick brown fox.xlsx")),
    ),
    (
        "file:///tika.apache.org/the quick brown fox.xlsx",
        Ok(Some("the quick brown fox.xlsx")),
        Ok(Some("tika.apache.org/the quick brown fox.xlsx")),
    ),
    (
        "a:/the quick:brown fox.xlsx",
        Ok(Some("brown fox.xlsx")),
        Ok(Some("the quick/brown fox.xlsx")),
    ),
    (
        "~",
        Err("Range [2, 1) out of bounds for length 1"),
        Err("Range [2, 1) out of bounds for length 1"),
    ),
    (
        "~foo",
        Err("Range [5, 4) out of bounds for length 4"),
        Err("Range [5, 4) out of bounds for length 4"),
    ),
    ("~foo/bar.txt", Ok(Some("bar.txt")), Ok(Some("bar.txt"))),
    ("~foo\\bar.txt", Ok(Some("bar.txt")), Ok(Some("bar.txt"))),
    (
        "\"",
        Err("Range [1, 0) out of bounds for length 1"),
        Ok(Some("%22.bin")),
    ),
    ("\"\"", Ok(None), Ok(Some("%22%22.bin"))),
    ("\"a.doc\"", Ok(Some("a.doc")), Ok(Some("%22a.doc%22.bin"))),
    (
        "//server/share/a.doc",
        Ok(Some("a.doc")),
        Ok(Some("share/a.doc")),
    ),
    (
        "\\\\server\\share\\a.doc",
        Ok(Some("a.doc")),
        Ok(Some("share/a.doc")),
    ),
    ("//a..b/x.doc", Ok(Some("x.doc")), Ok(Some("a.b/x.doc"))),
    ("//a./x.doc", Ok(Some("x.doc")), Ok(Some("x.doc"))),
    ("//-a/x.doc", Ok(Some("x.doc")), Ok(Some("-a/x.doc"))),
    ("//[::1]/x.doc", Ok(Some("x.doc")), Ok(Some("[/1]/x.doc"))),
    ("//::1/x.doc", Ok(Some("x.doc")), Ok(Some("x.doc"))),
    (
        "//1:2:3:4:5:6:7:8/x.doc",
        Ok(Some("x.doc")),
        Ok(Some("x.doc")),
    ),
    (
        "//::ffff:1.2.3.4/x.doc",
        Ok(Some("x.doc")),
        Ok(Some("x.doc")),
    ),
    (
        "//1::2::3/x.doc",
        Ok(Some("x.doc")),
        Ok(Some("1/2/3/x.doc")),
    ),
    ("///x.doc", Ok(Some("x.doc")), Ok(Some("x.doc"))),
    ("//", Ok(None), Ok(None)),
    ("/\\x.doc", Ok(Some("x.doc")), Ok(Some("x.doc"))),
    ("c:", Ok(None), Ok(Some("c.bin"))),
    ("c:x.doc", Ok(Some("x.doc")), Ok(Some("x.doc"))),
    ("C:x.doc", Ok(Some("x.doc")), Ok(Some("x.doc"))),
    ("c:\\x.doc", Ok(Some("x.doc")), Ok(Some("x.doc"))),
    (":a.doc", Ok(Some("a.doc")), Ok(Some("a.doc"))),
    ("/:a.doc", Ok(Some("a.doc")), Ok(Some("a.doc"))),
    ("ab:c.doc", Ok(Some("c.doc")), Ok(Some("ab/c.doc"))),
    ("a//\u{2028}", Ok(None), Ok(Some("a\u{2028}.bin"))),
    (
        "x.doc\u{a}",
        Ok(Some("x.doc%0A.bin")),
        Ok(Some("x.doc%0A.bin")),
    ),
    (
        "dir/noext",
        Ok(Some("noext.bin")),
        Ok(Some("dir/dir_noext.bin")),
    ),
    ("a/b/c", Ok(Some("c.bin")), Ok(Some("a/b/a_b_c.bin"))),
    ("a/b/", Ok(None), Ok(Some("a/a_b.bin"))),
    (
        ".htaccess",
        Ok(Some("_htaccess.bin")),
        Ok(Some("_htaccess.bin")),
    ),
    (
        "file.toolongext",
        Ok(Some("file.toolongext.bin")),
        Ok(Some("file.toolongext.bin")),
    ),
    ("a b/ .doc", Ok(None), Ok(None)),
    ("%2e%2e/x.doc", Ok(Some("x.doc")), Ok(Some("%2e%2e/x.doc"))),
    (
        "..\\..\\evil.exe",
        Ok(Some("evil.exe")),
        Ok(Some("evil.exe")),
    ),
    (
        "http://x.org//a/b/",
        Ok(None),
        Ok(Some("x.org/a/x.org_a_b.bin")),
    ),
    ("x://y/z://w/q.doc", Ok(Some("q.doc")), Ok(Some("w/q.doc"))),
    (
        "\u{e9}t\u{e9}/caf\u{e9}.txt",
        Ok(Some("caf\u{e9}.txt")),
        Ok(Some("\u{e9}t\u{e9}/caf\u{e9}.txt")),
    ),
    (
        "\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}.docx",
        Ok(Some(
            "\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}....docx",
        )),
        Ok(Some(
            "\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}....docx",
        )),
    ),
    (
        "dir/sub/abcdefghijklmnopqrstuvwxyz_abcdefghijklmnopqrstuvwxyz.docx",
        Ok(Some("abcdefghijklmnopqrstuvwxyz_abcdefghijklmno....docx")),
        Ok(Some("abcdefghijklmnopqrstuvwxyz_abcdefghijklmno....docx")),
    ),
    (
        "abcdefghijklmnopqrstuvwxyz/abcdefghijklmnopqrstuvwxyz/abc.docx",
        Ok(Some("abc.docx")),
        Ok(Some("abc.docx")),
    ),
    ("  .doc", Ok(None), Ok(None)),
    (" ", Ok(None), Ok(None)),
    ("a\u{9}b.doc", Ok(Some("a%09b.doc")), Ok(Some("a%09b.doc"))),
    (
        "a?b*c.doc",
        Ok(Some("a%3Fb%2Ac.doc")),
        Ok(Some("a%3Fb%2Ac.doc")),
    ),
    ("dir/a:b", Ok(Some("b.bin")), Ok(Some("dir/a/dir_a_b.bin"))),
];
const EXTENSIONS: &[(&str, &str)] = &[
    ("image/ocr-png", ".png"),
    ("text/plain; charset=UTF-8", ".def"),
    ("application/x-tika-unknown", ".def"),
    ("garbage", ".def"),
    ("application/pdf", ".pdf"),
    ("", ".def"),
    ("application/xhtml+xml", ".xhtml"),
    ("image/OCR-png", ".def"),
];

fn outcome(
    f: impl FnOnce() -> Option<String> + std::panic::UnwindSafe,
) -> Result<Option<String>, String> {
    std::panic::catch_unwind(f).map_err(|e| {
        e.downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default()
    })
}

#[test]
fn sanitized_names_and_paths_match_java() {
    for &(name, file_name, file_path) in NAMES {
        let ours = outcome(|| sanitize_filename(Some(name)));
        let java = file_name.map(|o| o.map(String::from)).map_err(String::from);
        assert_eq!(java, ours, "name of {name:?}");
        let ours = outcome(|| sanitize_path(Some(name)));
        let java = file_path.map(|o| o.map(String::from)).map_err(String::from);
        assert_eq!(java, ours, "path of {name:?}");
    }
}

#[test]
fn calculated_extensions_match_java() {
    for &(content_type, expected) in EXTENSIONS {
        let m = metadata(Some("x"), Some(content_type));
        assert_eq!(
            expected,
            filename_utils::calculate_extension(&m, ".def"),
            "{content_type:?}"
        );
    }
}
