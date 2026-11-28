// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.CleanPhoneText` and
//! `PhoneExtractingContentHandler`.

use std::fmt;
use std::sync::LazyLock;

use regex::{NoExpand, Regex};

use crate::metadata::Metadata;
use crate::sax::{ContentHandler, DefaultHandler, SaxResult};

/// `CleanPhoneText.cleanSubstitutions`: groups of (regex, replacement),
/// applied in order. Java's `\W` and `\d` are ASCII classes: `[\W_]` is
/// `[^a-zA-Z0-9]` and `\d` is `[0-9]` here.
const CLEAN_SUBSTITUTIONS: &[&[(&str, &str)]] = &[
    // first simply remove numeric entities
    &[("&#[0-9]{1,3};", "")],
    // handle common misspellings
    &[
        ("th0usand", "thousand"),
        ("th1rteen", "thirteen"),
        ("f0urteen", "fourteen"),
        ("e1ghteen", "eighteen"),
        ("n1neteen", "nineteen"),
        ("f1fteen", "fifteen"),
        ("s1xteen", "sixteen"),
        ("th1rty", "thirty"),
        ("e1ghty", "eighty"),
        ("n1nety", "ninety"),
        ("fourty", "forty"),
        ("f0urty", "forty"),
        ("e1ght", "eight"),
        ("f0rty", "forty"),
        ("f1fty", "fifty"),
        ("s1xty", "sixty"),
        ("zer0", "zero"),
        ("f0ur", "four"),
        ("f1ve", "five"),
        ("n1ne", "nine"),
        ("0ne", "one"),
        ("tw0", "two"),
        ("s1x", "six"),
    ],
];

/// The tens with compound forms, in Java's order.
const TENS: [(&str, u32); 8] = [
    ("twenty", 2),
    ("thirty", 3),
    ("forty", 4),
    ("fifty", 5),
    ("sixty", 6),
    ("seventy", 7),
    ("eighty", 8),
    ("ninety", 9),
];

const ONES: [&str; 9] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];

/// The groups after the misspellings, in Java's order.
const LATER_SUBSTITUTIONS: &[&[(&str, &str)]] = &[
    // larger units function as suffixes now
    &[("hundred", "00"), ("thousand", "000")],
    // single numeral words now
    &[
        ("seventeen", "17"),
        ("thirteen", "13"),
        ("fourteen", "14"),
        ("eighteen", "18"),
        ("nineteen", "19"),
        ("fifteen", "15"),
        ("sixteen", "16"),
        ("seventy", "70"),
        ("eleven", "11"),
        ("twelve", "12"),
        ("twenty", "20"),
        ("thirty", "30"),
        ("eighty", "80"),
        ("ninety", "90"),
        ("three", "3"),
        ("seven", "7"),
        ("eight", "8"),
        ("forty", "40"),
        ("fifty", "50"),
        ("sixty", "60"),
        ("zero", "0"),
        ("four", "4"),
        ("five", "5"),
        ("nine", "9"),
        ("one", "1"),
        ("two", "2"),
        ("six", "6"),
        ("ten", "10"),
    ],
    // now do letter for digit substitutions
    &[("oh", "0"), ("o", "0"), ("i", "1"), ("l", "1")],
];

/// Every substitution, compiled, in Java's order: the two leading groups,
/// the mixed compounds (`twenty[\W_]{0,3}1` → `twenty-one`), the
/// compounds to digits (`twenty-one` → `21`), then the rest.
static SUBSTITUTIONS: LazyLock<Vec<(Regex, String)>> = LazyLock::new(|| {
    let mut subs: Vec<(String, String)> = Vec::new();
    for group in CLEAN_SUBSTITUTIONS {
        subs.extend(group.iter().map(|(p, r)| (p.to_string(), r.to_string())));
    }
    for (ten, _) in TENS {
        for (i, one) in ONES.iter().enumerate() {
            subs.push((
                format!("{ten}[^a-zA-Z0-9]{{0,3}}{}", i + 1),
                format!("{ten}-{one}"),
            ));
        }
    }
    for (ten, digit) in TENS {
        for (i, one) in ONES.iter().enumerate() {
            subs.push((format!("{ten}-{one}"), format!("{digit}{}", i + 1)));
        }
    }
    for group in LATER_SUBSTITUTIONS {
        subs.extend(group.iter().map(|(p, r)| (p.to_string(), r.to_string())));
    }
    subs.into_iter()
        .map(|(p, r)| (Regex::new(&p).expect("valid pattern"), r))
        .collect()
});

/// `cleanPhoneRegex`: ten digits, area code and exchange not starting
/// with 0 or 1.
static CLEAN_PHONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("([2-9][0-9]{2}[2-9][0-9]{6})").expect("valid pattern"));

/// Java's `[\D+\s]`: anything but an ASCII digit.
static NON_DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new("[^0-9]").expect("valid pattern"));

/// `CleanPhoneText.clean(text)`: lower-cased, number words and look-alike
/// letters turned into digits, then everything but digits removed.
pub fn clean_phone_text(text: &str) -> String {
    let mut text = text.to_lowercase();
    for (pattern, replacement) in SUBSTITUTIONS.iter() {
        text = pattern
            .replace_all(&text, NoExpand(replacement))
            .into_owned();
    }
    NON_DIGITS.replace_all(&text, "").into_owned()
}

/// `CleanPhoneText.extractPhoneNumbers(text)`: the ten-digit numbers in
/// the cleaned text, without overlaps.
pub fn extract_phone_numbers(text: &str) -> Vec<String> {
    let text = clean_phone_text(text);
    let mut idx = 0;
    let mut numbers = Vec::new();
    while let Some(m) = CLEAN_PHONE.find_at(&text, idx) {
        let digits = m.as_str();
        // the cleaned text is ASCII digits: byte offsets are Java's
        let prefix = if m.start() > 0 {
            &text[m.start() - 1..m.start()]
        } else {
            ""
        };
        if digits.starts_with("82") && prefix == "*" {
            // this number overlaps with a *82 sequence. Java advances from
            // the previous search start, not the match. (Unreachable: the
            // cleaned text has no '*'.)
            idx += 2;
        } else {
            numbers.push(digits.to_string());
            idx = m.end();
        }
    }
    numbers
}

/// `PhoneExtractingContentHandler`: passes every event on and keeps the
/// text; at the end of the document, the phone numbers in it are queued
/// for the `phonenumbers` metadata key. Java adds them to the metadata
/// object it holds; here the caller applies them with
/// [`sync_metadata`](Self::sync_metadata).
pub struct PhoneExtractingContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    text: String,
    pending: Vec<String>,
}

impl fmt::Debug for PhoneExtractingContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhoneExtractingContentHandler")
            .field("pending", &self.pending)
            .finish_non_exhaustive()
    }
}

impl Default for PhoneExtractingContentHandler<'_> {
    /// The protected no-argument constructor: decorates a `DefaultHandler`.
    fn default() -> Self {
        Self::new(DefaultHandler)
    }
}

impl<'a> PhoneExtractingContentHandler<'a> {
    /// The metadata key the numbers go under.
    pub const PHONE_NUMBERS: &'static str = "phonenumbers";

    pub fn new(handler: impl ContentHandler + 'a) -> Self {
        PhoneExtractingContentHandler {
            handler: Box::new(handler),
            text: String::new(),
            pending: Vec::new(),
        }
    }

    /// `setContentHandler(handler)`.
    pub fn set_content_handler(&mut self, handler: impl ContentHandler + 'a) {
        self.handler = Box::new(handler);
    }

    /// Adds the numbers found so far (Java adds them at `endDocument`) to
    /// `metadata` under `phonenumbers`, once.
    pub fn sync_metadata(&mut self, metadata: &mut Metadata) {
        for number in self.pending.drain(..) {
            metadata.add_str(Self::PHONE_NUMBERS, number.as_str());
        }
    }
}

impl ContentHandler for PhoneExtractingContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }

    /// Numbers can be split across calls: all text is kept for the end.
    fn characters(&mut self, ch: &str) -> SaxResult {
        self.text.push_str(ch);
        match self.handler.characters(ch) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    fn end_document(&mut self) -> SaxResult {
        if let Err(e) = self.handler.end_document() {
            return self.handle_exception(e);
        }
        self.pending.extend(extract_phone_numbers(&self.text));
        Ok(())
    }
}
