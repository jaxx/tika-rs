// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.DurationFormatUtils`.

/// `formatMillis(duration)`: e.g. `"1 day, 2 hours, 1 minute, 5 seconds"`;
/// milliseconds only under a second. Days wrap at a week (Java's `% 7`),
/// and the sign is dropped.
pub fn format_millis(duration: i64) -> String {
    // Java's Math.abs: Long.MIN_VALUE stays negative
    let duration = duration.wrapping_abs();
    let mut sb = String::new();
    // Java casts to int before (secs) or after (the rest) the modulo
    let secs = (duration / 1000) as i32 % 60;
    let mins = ((duration / (1000 * 60)) % 60) as i32;
    let hrs = ((duration / (1000 * 60 * 60)) % 24) as i32;
    let days = ((duration / (1000 * 60 * 60 * 24)) % 7) as i32;
    add_unit_string(&mut sb, i64::from(days), "day");
    add_unit_string(&mut sb, i64::from(hrs), "hour");
    add_unit_string(&mut sb, i64::from(mins), "minute");
    add_unit_string(&mut sb, i64::from(secs), "second");
    if duration < 1000 {
        add_unit_string(&mut sb, duration, "millisecond");
    }
    sb
}

/// Adds the unit only if it is at least 1.
fn add_unit_string(sb: &mut String, unit: i64, unit_string: &str) {
    if unit >= 1 {
        if !sb.is_empty() {
            sb.push_str(", ");
        }
        sb.push_str(&format!("{unit} {unit_string}"));
        if unit > 1 {
            sb.push('s');
        }
    }
}
