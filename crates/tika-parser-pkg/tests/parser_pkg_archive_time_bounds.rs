// SPDX-License-Identifier: Apache-2.0

//! Java: `org.apache.tika.parser.pkg.ArchiveTimeBoundsTest`. Archive
//! header times are binary fields; a junk value must not reach `fs:*` as
//! an impossible year. `testZipNtfsOutOfBoundsDropped` waits on
//! `ZipParser`.

use tika_core::java::time::LocalDateTime;
use tika_core::metadata::{Metadata, file_system};
use tika_parser_pkg::abstract_archive_parser::{set_instant, set_local_time};

/// +30828-09-14T02:48:05Z
const YEAR_30828: i64 = 910_692_730_085_000;
/// 0999-01-01T00:00:00Z
const YEAR_0999: i64 = -30_641_760_000_000;
/// 2020-01-02T03:04:05Z
const VALID: i64 = 1_577_934_245_000;

// Java: ArchiveTimeBoundsTest#testInstantsOutOfBoundsDropped
#[test]
fn test_instants_out_of_bounds_dropped() {
    let mut m = Metadata::new();
    set_instant(&mut m, &file_system::CREATED, Some(YEAR_30828));
    set_instant(&mut m, &file_system::ACCESSED, Some(YEAR_0999));
    set_instant(&mut m, &file_system::MODIFIED, Some(VALID));
    assert_eq!(None, m.get(&file_system::CREATED));
    assert_eq!(None, m.get(&file_system::ACCESSED));
    assert_eq!(Some("2020-01-02T03:04:05Z"), m.get(&file_system::MODIFIED));
}

// Java: ArchiveTimeBoundsTest#testLocalTimeOutOfBoundsDropped (the
// LocalDateTime overload: the Date one needs the JVM's default zone)
#[test]
fn test_local_time_out_of_bounds_dropped() {
    let mut m = Metadata::new();
    set_local_time(
        &mut m,
        &file_system::CREATED,
        Some(LocalDateTime::of(30828, 9, 14, 2, 48, 5).unwrap()),
    );
    assert_eq!(None, m.get(&file_system::CREATED));
    set_local_time(
        &mut m,
        &file_system::MODIFIED,
        Some(LocalDateTime::of(2020, 1, 2, 3, 4, 5).unwrap()),
    );
    assert_eq!(Some("2020-01-02T03:04:05"), m.get(&file_system::MODIFIED));
}
