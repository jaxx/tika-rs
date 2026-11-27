// SPDX-License-Identifier: Apache-2.0

//! Port of `metadata/KeyPrefixTest.java`.

mod common;

use common::{panic_msg, unique};
use tika_core::metadata::{KeyPrefix, Provenance};

fn unique_prefix(label: &str) -> String {
    format!("keyprefix-test-{label}-{}:", unique())
}

// Java: KeyPrefixTest#testRejectsNullPrefix — no null in Rust; empty covers it.

// Java: KeyPrefixTest#testRejectsEmptyPrefix
#[test]
fn test_rejects_empty_prefix() {
    panic_msg(|| KeyPrefix::file("", "d"));
}

// Java: KeyPrefixTest#testRejectsReservedTkPrefix
#[test]
fn test_rejects_reserved_tk_prefix() {
    let msg = panic_msg(|| KeyPrefix::file("tk:", "d"));
    assert!(msg.contains("reserved"), "{msg}");
}

// Java: KeyPrefixTest#testRejectsReservedLegacyXTikaPrefix
#[test]
fn test_rejects_reserved_legacy_x_tika_prefix() {
    panic_msg(|| KeyPrefix::file("X-TIKA:", "d"));
}

// Java: KeyPrefixTest#testRejectsMissingTrailingDelimiter
#[test]
fn test_rejects_missing_trailing_delimiter() {
    let prefix = format!("keyprefix-test-no-delim-{}", unique());
    let msg = panic_msg(|| KeyPrefix::file(&prefix, "d"));
    assert!(msg.contains("must end with"), "{msg}");
}

// Java: KeyPrefixTest#testTrailingDelimiters
#[test]
fn test_trailing_delimiters() {
    for delim in [':', '-'] {
        KeyPrefix::file(&format!("{}{delim}", unique_prefix("delim-ok")), "d");
    }
    for delim in ['.', '_'] {
        let prefix = format!("{}{delim}", unique_prefix("delim-bad"));
        panic_msg(|| KeyPrefix::file(&prefix, "d"));
    }
}

// Java: KeyPrefixTest#testIdenticalRedeclarationReturnsIncumbent
#[test]
fn test_identical_redeclaration_returns_incumbent() {
    let prefix = unique_prefix("re-init");
    let first = KeyPrefix::file(&prefix, "same");
    assert!(first.same(&KeyPrefix::file(&prefix, "same")));
    assert!(first.same(&KeyPrefix::get(&prefix).unwrap()));
}

// Java: KeyPrefixTest#testConflictingRedeclarationThrows
#[test]
fn test_conflicting_redeclaration_throws() {
    let prefix = unique_prefix("conflict");
    KeyPrefix::file(&prefix, "first");
    let msg = panic_msg(|| KeyPrefix::tool(&prefix, "first"));
    assert!(msg.contains("already registered"), "{msg}");
    let msg = panic_msg(|| KeyPrefix::file(&prefix, "second"));
    assert!(msg.contains("already registered"), "{msg}");
}

// Java: KeyPrefixTest#testKeyUnchanged
#[test]
fn test_key_unchanged() {
    let kp = KeyPrefix::file(&unique_prefix("key"), "d");
    assert_eq!(format!("{}suffix", kp.prefix()), kp.key("suffix"));
}

// Java: KeyPrefixTest#testKeyRejectsNullOrEmptySuffix (empty only; no null)
#[test]
fn test_key_rejects_null_or_empty_suffix() {
    let kp = KeyPrefix::file(&unique_prefix("key-empty"), "d");
    panic_msg(|| kp.key(""));
}

// Java: KeyPrefixTest#testFileProvenancePreserved
#[test]
fn test_file_provenance_preserved() {
    let kp = KeyPrefix::file(&unique_prefix("prov-file"), "d");
    assert_eq!(Provenance::File, kp.provenance());
}

// Java: KeyPrefixTest#testToolProvenancePreserved
#[test]
fn test_tool_provenance_preserved() {
    let kp = KeyPrefix::tool(&unique_prefix("prov-tool"), "d");
    assert_eq!(Provenance::Tool, kp.provenance());
}

// Java: KeyPrefixTest#testRegisteredIncludesDeclaredPrefix
#[test]
fn test_registered_includes_declared_prefix() {
    let kp = KeyPrefix::file(&unique_prefix("registered"), "d");
    assert!(KeyPrefix::registered().iter().any(|k| k.same(&kp)));
}

// Not in Java tests: built-in prefixes are visible without touching them.
#[test]
fn builtin_prefix_registered() {
    assert!(KeyPrefix::get("custom:").is_some());
}
