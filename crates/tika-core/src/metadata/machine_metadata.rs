// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.MachineMetadata`.
//!
//! Metadata for describing machines, such as their architecture, type and
//! endian-ness

use super::Property;

pub const PREFIX: &str = "machine:";
pub const PLATFORM_SYSV: &str = "System V";
pub const PLATFORM_HPUX: &str = "HP-UX";
pub const PLATFORM_NETBSD: &str = "NetBSD";
pub const PLATFORM_LINUX: &str = "Linux";
pub const PLATFORM_SOLARIS: &str = "Solaris";
pub const PLATFORM_AIX: &str = "AIX";
pub const PLATFORM_IRIX: &str = "IRIX";
pub const PLATFORM_FREEBSD: &str = "FreeBSD";
pub const PLATFORM_TRU64: &str = "Tru64";
pub const PLATFORM_ARM: &str = "ARM";
pub const PLATFORM_EMBEDDED: &str = "Embedded";
pub const PLATFORM_WINDOWS: &str = "Windows";
pub const MACHINE_X86_32: &str = "x86-32";
pub const MACHINE_X86_64: &str = "x86-64";
pub const MACHINE_IA_64: &str = "IA-64";
pub const MACHINE_SPARC: &str = "SPARC";
pub const MACHINE_M68K: &str = "Motorola-68000";
pub const MACHINE_M88K: &str = "Motorola-88000";
pub const MACHINE_MIPS: &str = "MIPS";
pub const MACHINE_PPC: &str = "PPC";
pub const MACHINE_S370: &str = "S370";
pub const MACHINE_S390: &str = "S390";
pub const MACHINE_ARM: &str = "ARM";
pub const MACHINE_VAX: &str = "Vax";
pub const MACHINE_ALPHA: &str = "Alpha";
pub const MACHINE_EFI: &str = "EFI";
pub const MACHINE_M32R: &str = "M32R";
pub const MACHINE_SH3: &str = "SH3";
pub const MACHINE_SH4: &str = "SH4";
pub const MACHINE_SH5: &str = "SH5";
pub const MACHINE_UNKNOWN: &str = "Unknown";

properties! {
    ARCHITECTURE_BITS = Property::internal_closed_choice("machine:architectureBits", &["16", "32", "64", "8"]);
    PLATFORM = Property::internal_closed_choice("machine:platform", &["AIX", "ARM", "Embedded", "FreeBSD", "HP-UX", "IRIX", "Linux", "NetBSD", "Solaris", "System V", "Tru64", "Windows"]);
    MACHINE_TYPE = Property::internal_closed_choice("machine:machineType", &["ARM", "Alpha", "EFI", "IA-64", "M32R", "MIPS", "Motorola-68000", "Motorola-88000", "PPC", "S370", "S390", "SH3", "SH4", "SH5", "SPARC", "Unknown", "Vax", "x86-32", "x86-64"]);
    ENDIAN = Property::internal_closed_choice("machine:endian", &["Big", "Little"]);
}

/// Byte order of a machine format. Java `MachineMetadata.Endian`
/// (a final class with two constants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Endian {
    name: &'static str,
    msb: bool,
}

impl Endian {
    pub const LITTLE: Endian = Endian {
        name: "Little",
        msb: false,
    };
    pub const BIG: Endian = Endian {
        name: "Big",
        msb: true,
    };

    pub fn get_name(&self) -> &'static str {
        self.name
    }

    pub fn is_msb(&self) -> bool {
        self.msb
    }
}
