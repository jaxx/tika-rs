// SPDX-License-Identifier: Apache-2.0

//! `DurationFormatUtils` (no Java test class).

use tika_core::utils::duration_format_utils::format_millis;

#[test]
fn format_millis_units() {
    assert_eq!("", format_millis(0));
    assert_eq!("1 millisecond", format_millis(1));
    assert_eq!("999 milliseconds", format_millis(999));
    assert_eq!("1 second", format_millis(1000));
    // milliseconds only under a second
    assert_eq!("1 second", format_millis(1999));
    assert_eq!("1 minute, 1 second", format_millis(61_000));
    assert_eq!("2 hours", format_millis(7_200_000));
    assert_eq!(
        "1 day, 1 hour, 1 minute, 1 second",
        format_millis(90_061_000)
    );
    assert_eq!("3 days, 2 minutes", format_millis(3 * 86_400_000 + 120_000));
    // days wrap at a week; the sign is dropped
    assert_eq!("1 day", format_millis(8 * 86_400_000));
    assert_eq!("", format_millis(7 * 86_400_000));
    assert_eq!("1 second", format_millis(-1500));
}
