// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.SafeContentHandler`.

use std::fmt;

use crate::sax::{Attributes, ContentHandler, SaxResult};

/// `SafeContentHandler.isInvalid(int)`: not a valid XML 1.0 character.
pub fn is_invalid_xml(ch: u32) -> bool {
    if ch < 0x20 {
        ch != 0x09 && ch != 0x0A && ch != 0x0D
    } else if ch < 0xE000 {
        ch > 0xD7FF
    } else if ch < 0x10000 {
        ch > 0xFFFD
    } else {
        ch > 0x10FFFF
    }
}

/// Replaces characters that are invalid in XML (in text and attribute
/// values) with U+FFFD before passing events on. The validity test is a
/// parameter where Java subclasses override `isInvalid(int)`.
pub struct SafeContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    is_invalid: fn(u32) -> bool,
}

impl fmt::Debug for SafeContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SafeContentHandler").finish_non_exhaustive()
    }
}

/// Which event the filtered text goes to.
#[derive(Clone, Copy)]
enum Output {
    Characters,
    IgnorableWhitespace,
}

impl<'a> SafeContentHandler<'a> {
    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        Self::with_validity(handler, is_invalid_xml)
    }

    /// A subclass's `isInvalid(int)` override.
    pub fn with_validity(handler: impl ContentHandler + 'a, is_invalid: fn(u32) -> bool) -> Self {
        SafeContentHandler {
            handler: Box::new(handler),
            is_invalid,
        }
    }

    fn is_invalid_str(&self, value: &str) -> bool {
        value.chars().any(|c| (self.is_invalid)(u32::from(c)))
    }

    /// `filter`: the valid runs and a replacement per invalid char, each
    /// as its own event (the last run is always sent, even empty).
    fn filter(&mut self, ch: &str, output: Output) -> SaxResult {
        let mut start = 0;
        for (i, c) in ch.char_indices() {
            if (self.is_invalid)(u32::from(c)) {
                if i > start {
                    self.output(&ch[start..i], output)?;
                }
                self.output("\u{FFFD}", output)?;
                start = i + c.len_utf8();
            }
        }
        self.output(&ch[start..], output)
    }

    /// `super.characters` / `super.ignorableWhitespace`.
    fn output(&mut self, s: &str, output: Output) -> SaxResult {
        let r = match output {
            Output::Characters => self.handler.characters(s),
            Output::IgnorableWhitespace => self.handler.ignorable_whitespace(s),
        };
        match r {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    /// `filter` into a string (an attribute value).
    fn filtered(&self, value: &str) -> String {
        value
            .chars()
            .map(|c| {
                if (self.is_invalid)(u32::from(c)) {
                    '\u{FFFD}'
                } else {
                    c
                }
            })
            .collect()
    }
}

impl ContentHandler for SafeContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }

    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        let first_invalid = (0..atts.get_length())
            .find(|&i| self.is_invalid_str(atts.get_value(i).unwrap_or_default()));
        let filtered;
        let atts = match first_invalid {
            Some(i) => {
                let mut f = Attributes::new();
                for j in 0..atts.get_length() {
                    let mut value = atts.get_value(j).unwrap_or_default().to_string();
                    if j >= i && self.is_invalid_str(&value) {
                        value = self.filtered(&value);
                    }
                    f.add_attribute(
                        atts.get_uri(j).unwrap_or_default(),
                        atts.get_local_name(j).unwrap_or_default(),
                        atts.get_q_name(j).unwrap_or_default(),
                        atts.get_type(j).unwrap_or_default(),
                        &value,
                    );
                }
                filtered = f;
                &filtered
            }
            None => atts,
        };
        match self.handler.start_element(uri, local_name, name, atts) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        self.filter(ch, Output::Characters)
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        self.filter(ch, Output::IgnorableWhitespace)
    }
}
