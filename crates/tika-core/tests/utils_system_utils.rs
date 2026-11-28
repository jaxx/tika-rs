// SPDX-License-Identifier: Apache-2.0

//! `SystemUtils` (no Java test class).

use tika_core::utils::system_utils::{self, does_os_version_contain, is_os_name_match};

#[test]
fn name_and_version_matching() {
    assert!(is_os_name_match(Some("Windows 11"), "Windows"));
    assert!(
        !is_os_name_match(Some("windows"), "Windows"),
        "case-sensitive"
    );
    assert!(!is_os_name_match(None, "Linux"));
    assert!(does_os_version_contain(
        Some("5.15.167.4-microsoft-standard-WSL2"),
        "WSL"
    ));
    assert!(!does_os_version_contain(Some("6.8.0-45-generic"), "WSL"));
    assert!(!does_os_version_contain(None, "WSL"));
}

#[test]
fn this_os() {
    assert!(system_utils::OS_NAME.is_some());
    assert_eq!(cfg!(windows), *system_utils::IS_OS_WINDOWS);
    assert_eq!(cfg!(target_os = "linux"), *system_utils::IS_OS_LINUX);
    assert_eq!(cfg!(target_os = "macos"), *system_utils::IS_OS_MAC_OSX);
    assert_eq!(*system_utils::IS_OS_MAC_OSX, *system_utils::IS_OS_MAC);
    assert_eq!(
        cfg!(any(target_os = "linux", target_os = "macos")),
        *system_utils::IS_OS_UNIX
    );
    if !*system_utils::IS_OS_LINUX {
        assert!(!*system_utils::IS_OS_VERSION_WSL);
    }
    assert!(!*system_utils::IS_OS_AIX && !*system_utils::IS_OS_OS2);
}
