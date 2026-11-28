// SPDX-License-Identifier: Apache-2.0

//! `java.util` behaviour that leaks into output: `HashMap` iteration order.

/// `String.hashCode()`: `s[0]*31^(n-1) + ... + s[n-1]` over UTF-16 units,
/// with `int` overflow.
pub fn string_hash_code(s: &str) -> i32 {
    s.encode_utf16()
        .fold(0i32, |h, u| h.wrapping_mul(31).wrapping_add(i32::from(u)))
}

/// A `java.util.HashMap<String, V>` that iterates in Java's order: by
/// bucket (`(h ^ h >>> 16) & (capacity - 1)`), then insertion order within
/// a bucket. Capacity starts at 16 and doubles past a 0.75 load factor;
/// `clear` keeps it, as Java's does. (Buckets that Java would turn into
/// trees, 8+ colliding keys in a table of 64+, are not modelled.)
#[derive(Debug, Clone)]
pub struct JavaHashMap<V> {
    entries: Vec<(String, V)>,
    /// key -> its index in `entries` (lookups stay O(1))
    index: std::collections::HashMap<String, usize>,
    capacity: usize,
}

impl<V> Default for JavaHashMap<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V> JavaHashMap<V> {
    pub fn new() -> Self {
        JavaHashMap {
            entries: Vec::new(),
            index: std::collections::HashMap::new(),
            capacity: 16,
        }
    }

    /// `put`: a present key keeps its place and takes the new value.
    pub fn put(&mut self, key: &str, value: V) {
        if let Some(&i) = self.index.get(key) {
            self.entries[i].1 = value;
            return;
        }
        self.index.insert(key.to_string(), self.entries.len());
        self.entries.push((key.to_string(), value));
        while self.entries.len() * 4 > self.capacity * 3 {
            self.capacity *= 2;
        }
    }

    pub fn get(&self, key: &str) -> Option<&V> {
        self.index.get(key).map(|&i| &self.entries[i].1)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }

    fn bucket(&self, key: &str) -> usize {
        let h = string_hash_code(key);
        let spread = h ^ ((h as u32) >> 16) as i32;
        (spread as u32 as usize) & (self.capacity - 1)
    }

    /// Entries in Java's iteration order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &V)> {
        let mut order: Vec<(usize, usize)> = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (self.bucket(k), i))
            .collect();
        order.sort();
        order.into_iter().map(|(_, i)| {
            let (k, v) = &self.entries[i];
            (k.as_str(), v)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_codes_match_java() {
        assert_eq!(0, string_hash_code(""));
        assert_eq!(99_162_322, string_hash_code("hello"));
        // overflow wraps; non-BMP counts as two units
        assert_eq!(
            -2_078_206_768,
            string_hash_code("http://www.w3.org/1999/xhtml")
        );
        assert_eq!(1_772_899, string_hash_code("😀"));
    }

    #[test]
    fn iterates_by_bucket() {
        let mut m = JavaHashMap::new();
        // "b" hashes to bucket 2, "a" to 1, "q" (113) to 1 as well
        m.put("b", 1);
        m.put("q", 2);
        m.put("a", 3);
        let keys: Vec<&str> = m.iter().map(|(k, _)| k).collect();
        assert_eq!(vec!["q", "a", "b"], keys);
        m.put("q", 4);
        assert_eq!(Some(&4), m.get("q"));
    }
}
