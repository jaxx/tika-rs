// SPDX-License-Identifier: Apache-2.0

//! Port of `XPIDetectionTest`.

mod common;

use common::*;

fn detect(names: &[&str]) -> String {
    let entries: Vec<(&str, &[u8], bool)> = names.iter().map(|n| (*n, &b"x"[..], false)).collect();
    detect_bytes(zip_of(&entries))
}

// Java: XPIDetectionTest#testMozillaAddOns
#[test]
fn test_mozilla_add_ons() {
    assert_eq!(
        "application/x-xpinstall",
        detect(&["install.rdf", "chrome.manifest"])
    );
    assert_eq!(
        "application/x-xpinstall",
        detect(&[
            "manifest.json",
            "META-INF/manifest.mf",
            "META-INF/mozilla.rsa"
        ])
    );
    // unsigned WebExtensions are shared with Chromium
    assert_eq!(
        "application/zip",
        detect(&["manifest.json", "background.js"])
    );
    assert_eq!("application/zip", detect(&["addon/install.rdf"]));
}
