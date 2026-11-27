// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/FilenameUtilsTest.java`
//! (MIME-free part). Pending phase 2 (`MimeTypes`): `testEmbeddedFileNames`,
//! `testEmbeddedFilePaths`, `testCalculateExtensionUnknownValue`.
//! n/a: `normalizeWithNull`.

use std::path::{Path, PathBuf};

use tika_core::io::filename_utils;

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
