// SPDX-License-Identifier: Apache-2.0

//! Helpers that reproduce Java standard-library semantics.

/// Java `String.trim()`: strips every leading/trailing char `<= U+0020`
/// (ASCII control chars included), not Unicode whitespace.
pub fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= '\u{20}')
}

#[cfg(test)]
mod tests {
    use super::java_trim;

    #[test]
    fn trims_controls_not_unicode_space() {
        assert_eq!(java_trim("\r\n\t a \u{1}"), "a");
        assert_eq!(java_trim("\u{a0}a\u{a0}"), "\u{a0}a\u{a0}");
    }
}
