// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.TextStatistics`.

/// A histogram of the bytes seen in a stream.
///
/// Counts are Java `int`s and the ratio tests use `int` arithmetic, which
/// wraps past 2^31 (about 21 MB of input for `total * 100`); the wrapping
/// is kept.
#[derive(Debug, Clone)]
pub struct TextStatistics {
    counts: [i32; 256],
    total: i32,
}

impl Default for TextStatistics {
    fn default() -> Self {
        TextStatistics {
            counts: [0; 256],
            total: 0,
        }
    }
}

impl TextStatistics {
    pub fn new() -> Self {
        Self::default()
    }

    /// `addData(buffer, offset, length)`.
    pub fn add_data(&mut self, buffer: &[u8]) {
        for &b in buffer {
            self.counts[usize::from(b)] = self.counts[usize::from(b)].wrapping_add(1);
            self.total = self.total.wrapping_add(1);
        }
    }

    /// At least one byte, under 2% control bytes and over 90% ASCII.
    pub fn is_mostly_ascii(&self) -> bool {
        let control = self.count_range(0, 0x20);
        let ascii = self.count_range(0x20, 128);
        let safe = self.count_safe_control();
        self.total > 0
            && control.wrapping_sub(safe).wrapping_mul(100) < self.total.wrapping_mul(2)
            && ascii.wrapping_add(safe).wrapping_mul(100) > self.total.wrapping_mul(90)
    }

    /// Whether the bytes look like UTF-8 encoded text.
    pub fn looks_like_utf8(&self) -> bool {
        let control = self.count_range(0, 0x20);
        let mut utf8 = self.count_range(0x20, 0x80);
        let safe = self.count_safe_control();

        let mut expected_continuation = 0i32;
        let leading = [
            self.count_range(0xc0, 0xe0),
            self.count_range(0xe0, 0xf0),
            self.count_range(0xf0, 0xf8),
        ];
        for (i, &l) in leading.iter().enumerate() {
            utf8 = utf8.wrapping_add(l);
            expected_continuation =
                expected_continuation.wrapping_add((i as i32 + 1).wrapping_mul(l));
        }

        let continuation = self.count_range(0x80, 0xc0);
        utf8 > 0
            && continuation <= expected_continuation
            && continuation >= expected_continuation.wrapping_sub(3)
            && self.count_range(0xf8, 0x100) == 0
            && control.wrapping_sub(safe).wrapping_mul(100) < utf8.wrapping_mul(2)
    }

    /// `count()`: all bytes seen.
    pub fn count(&self) -> i32 {
        self.total
    }

    /// `count(b)`: occurrences of one byte.
    pub fn count_of(&self, b: u8) -> i32 {
        self.counts[usize::from(b)]
    }

    /// Control bytes: below 0x20, except tab, LF, CR, form feed and escape.
    pub fn count_control(&self) -> i32 {
        self.count_range(0, 0x20)
            .wrapping_sub(self.count_safe_control())
    }

    /// Seven-bit non-control bytes.
    pub fn count_safe_ascii(&self) -> i32 {
        self.count_range(0x20, 128)
            .wrapping_add(self.count_safe_control())
    }

    /// Bytes with the high bit set.
    pub fn count_eight_bit(&self) -> i32 {
        self.count_range(128, 256)
    }

    fn count_range(&self, from: usize, to: usize) -> i32 {
        self.counts[from..to]
            .iter()
            .fold(0i32, |a, &c| a.wrapping_add(c))
    }

    fn count_safe_control(&self) -> i32 {
        [b'\t', b'\n', b'\r', 0x0c, 0x1b]
            .iter()
            .fold(0i32, |a, &b| a.wrapping_add(self.count_of(b)))
    }
}
