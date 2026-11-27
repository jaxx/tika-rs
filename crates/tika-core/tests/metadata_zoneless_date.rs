// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/metadata/MetadataZonelessDateTest.java`.
//!
//! Java sets a +14h JVM default zone to prove it is ignored; Rust has none.

use tika_core::java::time::Instant;
use tika_core::metadata::{Metadata, tika_core_properties as tcp};
use tika_core::utils::date_utils;

fn get_date(stored: &str) -> Instant {
    let mut m = Metadata::new();
    m.set(&tcp::CREATED, stored);
    m.get_date(&tcp::CREATED).unwrap()
}

fn instant(s: &str) -> Instant {
    Instant::parse(s).unwrap()
}

// Java: MetadataZonelessDateTest#testGetDateIgnoresJvmZone
#[test]
fn test_get_date_ignores_jvm_zone() {
    assert_eq!(
        instant("2010-01-10T13:00:19Z"),
        get_date("2010-01-10T13:00:19")
    );
    assert_eq!(instant("2010-01-10T12:00:00Z"), get_date("2010-01-10"));
    assert_eq!(
        instant("2010-01-10T13:00:19Z"),
        get_date("2010-01-10T13:00:19Z")
    );
    assert_eq!(
        instant("2010-01-10T12:00:19Z"),
        get_date("2010-01-10T13:00:19+01:00")
    );
}

// Java: MetadataZonelessDateTest#testGarbageIsNull
#[test]
fn test_garbage_is_null() {
    let mut m = Metadata::new();
    for garbage in ["0-00-00T00:00:00Z", "0000-00-00", "2019", "INVALID"] {
        m.set(&tcp::CREATED, garbage);
        assert_eq!(None, m.get_date(&tcp::CREATED), "{garbage}");
        assert_eq!(None, date_utils::try_to_parse(garbage), "{garbage}");
    }
}
