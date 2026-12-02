// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.csv.TextAndCSVConfig`.

use std::collections::HashMap;

use tika_core::error::TikaError;

const DEFAULT_MARK_LIMIT: i32 = 20000;
const DEFAULT_MIN_CONFIDENCE: f64 = 0.50;

/// `TextAndCSVConfig`: the delimiters the sniffer tries (with the names
/// that appear in `Content-Type` and `csv:delimiter`), how many chars it
/// reads, and the confidence it needs. Put one in the `ParseContext` to
/// override the parser's own.
#[derive(Debug, Clone, PartialEq)]
pub struct TextAndCSVConfig {
    name_to_delimiter: HashMap<String, char>,
    /// Java's `HashMap<Character, String>`, in its iteration order: the
    /// sniffer tries the delimiters in this order, and a stable sort keeps
    /// it among equal confidences.
    delimiter_to_name: Vec<(char, String)>,
    mark_limit: i32,
    min_confidence: f64,
}

impl Default for TextAndCSVConfig {
    fn default() -> Self {
        let mut config = TextAndCSVConfig {
            name_to_delimiter: HashMap::new(),
            delimiter_to_name: Vec::new(),
            mark_limit: DEFAULT_MARK_LIMIT,
            min_confidence: DEFAULT_MIN_CONFIDENCE,
        };
        // the static initializer's insertion order
        config.set_name_to_delimiter_character_map([
            ("comma", ','),
            ("tab", '\t'),
            ("pipe", '|'),
            ("semicolon", ';'),
        ]);
        config
    }
}

/// The iteration order of a `java.util.HashMap<Character, _>` filled in
/// `entries`' order: by bucket (a char's hash is its value; the table is 16
/// buckets, doubling past 3/4 full), then insertion order within a bucket.
/// A key put again keeps its place and takes the new value.
fn java_hash_map_order<V>(entries: impl IntoIterator<Item = (char, V)>) -> Vec<(char, V)> {
    let mut unique: Vec<(char, V)> = Vec::new();
    for (k, v) in entries {
        match unique.iter_mut().find(|(c, _)| *c == k) {
            Some(e) => e.1 = v,
            None => unique.push((k, v)),
        }
    }
    let mut capacity = 16usize;
    while unique.len() > capacity * 3 / 4 {
        capacity *= 2;
    }
    let bucket = |c: char| {
        let h = c as u32;
        ((h ^ (h >> 16)) as usize) & (capacity - 1)
    };
    // a stable sort keeps insertion order within a bucket
    unique.sort_by_key(|(c, _)| bucket(*c));
    unique
}

impl TextAndCSVConfig {
    pub fn new() -> Self {
        Self::default()
    }

    /// `getNameToDelimiterMap()`.
    pub fn get_name_to_delimiter_map(&self) -> &HashMap<String, char> {
        &self.name_to_delimiter
    }

    /// `getDelimiterToNameMap()`, in Java's iteration order.
    pub fn get_delimiter_to_name_map(&self) -> &[(char, String)] {
        &self.delimiter_to_name
    }

    /// `getDelimiterToNameMap().get(delimiter)`.
    pub fn delimiter_name(&self, delimiter: char) -> Option<&str> {
        self.delimiter_to_name
            .iter()
            .find(|(c, _)| *c == delimiter)
            .map(|(_, n)| n.as_str())
    }

    /// `setNameToDelimiterCharacterMap(map)`: `map` in its own iteration
    /// order (a JSON configuration's order).
    pub fn set_name_to_delimiter_character_map<K: Into<String>>(
        &mut self,
        map: impl IntoIterator<Item = (K, char)>,
    ) {
        let entries: Vec<(String, char)> = map.into_iter().map(|(k, c)| (k.into(), c)).collect();
        self.name_to_delimiter = entries.iter().cloned().collect();
        self.delimiter_to_name = java_hash_map_order(entries.into_iter().map(|(n, c)| (c, n)));
    }

    /// `setNameToDelimiterMap(map)`: each value must be one char.
    pub fn set_name_to_delimiter_map<K: Into<String>, V: AsRef<str>>(
        &mut self,
        map: impl IntoIterator<Item = (K, V)>,
    ) -> Result<(), TikaError> {
        let mut m = Vec::new();
        for (k, v) in map {
            let v = v.as_ref();
            // Java: String.length(), UTF-16 units
            if v.encode_utf16().count() != 1 {
                return Err(TikaError::config(format!(
                    "delimiter must be a single character: {v}"
                )));
            }
            m.push((k.into(), v.chars().next().expect("one char")));
        }
        self.set_name_to_delimiter_character_map(m);
        Ok(())
    }

    pub fn get_mark_limit(&self) -> i32 {
        self.mark_limit
    }

    pub fn set_mark_limit(&mut self, mark_limit: i32) {
        self.mark_limit = mark_limit;
    }

    pub fn get_min_confidence(&self) -> f64 {
        self.min_confidence
    }

    pub fn set_min_confidence(&mut self, min_confidence: f64) {
        self.min_confidence = min_confidence;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_delimiters_in_java_hash_map_order() {
        let order: Vec<char> = TextAndCSVConfig::default()
            .get_delimiter_to_name_map()
            .iter()
            .map(|(c, _)| *c)
            .collect();
        // buckets 9, 11, 12, 12
        assert_eq!(vec!['\t', ';', ',', '|'], order);
    }
}
