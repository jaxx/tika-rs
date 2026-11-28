// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.RegexCaptureParser` and
//! `RegexCaptureParserConfig`.

use std::collections::BTreeSet;
use std::io::Read;

use indexmap::IndexMap;

use crate::error::TikaError;
use crate::io::TikaInputStream;
use crate::java::lang::new_string_utf8;
use crate::java::regex::{JavaRegex, PatternSyntaxError};
use crate::java::util::JavaHashMap;
use crate::metadata::Metadata;
use crate::mime::{MediaType, TEXT_PLAIN};
use crate::parser::{ParseContext, Parser};
use crate::sax::ContentHandler;

/// `RegexCaptureParserConfig`: metadata key → Java regex. A capture
/// pattern's group 1 becomes a value of its key; a match pattern sets its
/// key to `"true"`. The maps keep insertion order; the parser visits them
/// in Java's `HashMap` order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegexCaptureParserConfig {
    pub capture_map: IndexMap<String, String>,
    pub match_map: IndexMap<String, String>,
    /// Pass each line to the handler as `characters` (default false).
    pub write_content: bool,
}

/// `RegexCaptureParser`: reads `text/plain` as UTF-8, line by line, and
/// turns pattern matches into metadata. Not in the default parser list
/// (`@TikaComponent(spi = false)`).
#[derive(Debug)]
pub struct RegexCaptureParser {
    config: RegexCaptureParserConfig,
    capture_map: JavaHashMap<JavaRegex>,
    match_map: JavaHashMap<JavaRegex>,
}

/// `Pattern.compile` for each entry, keyed as Java's `HashMap`.
fn compile_all(
    map: &IndexMap<String, String>,
) -> Result<JavaHashMap<JavaRegex>, PatternSyntaxError> {
    let mut out = JavaHashMap::new();
    for (key, pattern) in map {
        out.put(key, JavaRegex::new(pattern)?);
    }
    Ok(out)
}

/// `BufferedReader.readLine` over the whole text: lines end at `\n`, `\r`
/// or `\r\n`, which are not part of the line; a final terminator starts no
/// empty line.
pub(crate) fn read_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                lines.push(&text[start..i]);
                i += 1;
                start = i;
            }
            b'\r' => {
                lines.push(&text[start..i]);
                i += if bytes.get(i + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < bytes.len() {
        lines.push(&text[start..]);
    }
    lines
}

impl RegexCaptureParser {
    /// `new RegexCaptureParser(config)`. A bad pattern is an error (Java
    /// throws the unchecked `PatternSyntaxException`).
    pub fn new(config: RegexCaptureParserConfig) -> Result<Self, PatternSyntaxError> {
        Ok(RegexCaptureParser {
            capture_map: compile_all(&config.capture_map)?,
            match_map: compile_all(&config.match_map)?,
            config,
        })
    }

    /// `getConfig()`.
    pub fn get_config(&self) -> &RegexCaptureParserConfig {
        &self.config
    }
}

impl Default for RegexCaptureParser {
    /// `new RegexCaptureParser()`: no patterns.
    fn default() -> Self {
        Self::new(RegexCaptureParserConfig::default()).expect("no patterns")
    }
}

impl Parser for RegexCaptureParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([TEXT_PLAIN.clone()])
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        // InputStreamReader(UTF_8): Java's malformed-input replacement
        let mut bytes = Vec::new();
        tis.read_to_end(&mut bytes)?;
        let text = new_string_utf8(&bytes);

        // key → values in first-seen order (Java: LinkedHashSet), the keys
        // in Java's HashMap order
        let mut key_vals: JavaHashMap<Vec<Option<String>>> = JavaHashMap::new();
        for line in read_lines(&text) {
            for (key, pattern) in self.capture_map.iter() {
                if let Some(m) = pattern.find(line) {
                    // Java's group(1): an error when the pattern has no
                    // group, null when the group did not take part
                    let value = m.group(1).map(str::to_string);
                    let mut values = key_vals.get(key).cloned().unwrap_or_default();
                    if !values.contains(&value) {
                        values.push(value);
                    }
                    key_vals.put(key, values);
                }
            }
            for (key, pattern) in self.match_map.iter() {
                if pattern.find(line).is_some() {
                    metadata.set_str(key, "true");
                }
            }
            if self.config.write_content {
                handler.characters(line)?;
            }
        }
        for (key, values) in key_vals.iter() {
            for value in values {
                // a group that took no part is Java's null
                metadata.add_str(key, value.as_deref());
            }
        }
        Ok(())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.RegexCaptureParser"
    }
}
