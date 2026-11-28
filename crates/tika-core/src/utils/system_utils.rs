// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.SystemUtils` (from commons-lang): which
//! OS this is.
//!
//! Java reads the `os.name` and `os.version` system properties. Here
//! `OS_NAME` is the JVM's spelling of the OS Rust was built for (`Linux`,
//! `Mac OS X`, `Windows`, `AIX`, `SunOS`, ...; on Windows without Java's
//! version suffix, `Windows 11`), and `OS_VERSION` is the kernel release
//! on Linux and the BSDs (`uname -r`, as Java, which is what WSL
//! detection reads) and the OS version elsewhere.

use std::sync::LazyLock;

use sysinfo::System;

/// `OS_NAME`.
pub static OS_NAME: LazyLock<Option<String>> = LazyLock::new(|| {
    Some(
        match std::env::consts::OS {
            "linux" | "android" => "Linux",
            "macos" => "Mac OS X",
            "windows" => "Windows",
            "aix" => "AIX",
            "solaris" | "illumos" => "SunOS",
            "freebsd" => "FreeBSD",
            "netbsd" => "NetBSD",
            "openbsd" => "OpenBSD",
            "dragonfly" => "DragonFlyBSD",
            "ios" => "iOS",
            other => other,
        }
        .to_string(),
    )
});

/// `OS_VERSION`.
pub static OS_VERSION: LazyLock<Option<String>> = LazyLock::new(|| {
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        System::os_version().ok()
    } else {
        System::kernel_version().ok()
    }
});

fn os_matches_name(prefix: &str) -> bool {
    is_os_name_match(OS_NAME.as_deref(), prefix)
}

macro_rules! os_flag {
    ($(#[$doc:meta])* $name:ident = $init:expr) => {
        $(#[$doc])*
        pub static $name: LazyLock<bool> = LazyLock::new(|| $init);
    };
}

os_flag!(
    /// `IS_OS_AIX`.
    IS_OS_AIX = os_matches_name("AIX")
);
os_flag!(
    /// `IS_OS_HP_UX`.
    IS_OS_HP_UX = os_matches_name("HP-UX")
);
os_flag!(
    /// `IS_OS_IRIX`.
    IS_OS_IRIX = os_matches_name("Irix")
);
os_flag!(
    /// `IS_OS_LINUX`.
    IS_OS_LINUX = os_matches_name("Linux") || os_matches_name("LINUX")
);
os_flag!(
    /// `IS_OS_MAC`.
    IS_OS_MAC = os_matches_name("Mac")
);
os_flag!(
    /// `IS_OS_MAC_OSX`.
    IS_OS_MAC_OSX = os_matches_name("Mac OS X")
);
os_flag!(
    /// `IS_OS_OS2`.
    IS_OS_OS2 = os_matches_name("OS/2")
);
os_flag!(
    /// `IS_OS_SOLARIS`.
    IS_OS_SOLARIS = os_matches_name("Solaris")
);
os_flag!(
    /// `IS_OS_SUN_OS`.
    IS_OS_SUN_OS = os_matches_name("SunOS")
);
os_flag!(
    /// `IS_OS_UNIX`: AIX, HP-UX, Irix, Linux, Mac OS X, Solaris or SunOS
    /// (as Java, not the BSDs).
    IS_OS_UNIX = *IS_OS_AIX
        || *IS_OS_HP_UX
        || *IS_OS_IRIX
        || *IS_OS_LINUX
        || *IS_OS_MAC_OSX
        || *IS_OS_SOLARIS
        || *IS_OS_SUN_OS
);
os_flag!(
    /// `IS_OS_WINDOWS`.
    IS_OS_WINDOWS = os_matches_name("Windows")
);
os_flag!(
    /// `IS_OS_VERSION_WSL`: Linux under WSL (the kernel release names it).
    IS_OS_VERSION_WSL = does_os_version_contain(OS_VERSION.as_deref(), "WSL")
);

/// `isOSNameMatch(osName, osNamePrefix)`.
pub fn is_os_name_match(os_name: Option<&str>, os_name_prefix: &str) -> bool {
    os_name.is_some_and(|n| n.starts_with(os_name_prefix))
}

/// `doesOSVersionContain(osVersion, osVersionSearch)`.
pub fn does_os_version_contain(os_version: Option<&str>, os_version_search: &str) -> bool {
    os_version.is_some_and(|v| v.contains(os_version_search))
}
