// SPDX-License-Identifier: Apache-2.0

//! Port of commons-csv 1.14.1's `CSVParser` record loop and `Lexer`, for
//! the one format Tika uses: `CSVFormat.EXCEL` with a single-character
//! delimiter. EXCEL has no escape character, no comment marker, keeps
//! empty lines, does not trim, allows trailing data after a closing quote
//! and accepts EOF inside quotes, so the lexer never fails on its input.

use std::collections::VecDeque;
use std::io;

use tika_core::error::TikaError;
use tika_core::java::io::Reader;

/// `Constants.UNDEFINED`: no char read yet.
const UNDEFINED: i32 = -2;
/// `IOUtils.EOF`.
const EOF: i32 = -1;
const CR: i32 = '\r' as i32;
const LF: i32 = '\n' as i32;
const QUOTE: i32 = '"' as i32;

/// `CSVFormat.EXCEL.builder().setDelimiter(delimiter).get()`'s checks:
/// Java's `IllegalArgumentException`s.
pub(crate) fn validate_excel_delimiter(delimiter: char) -> Result<(), TikaError> {
    let illegal = |message: &str| TikaError::Runtime {
        class_name: "java.lang.IllegalArgumentException",
        message: message.to_string(),
    };
    if delimiter == '\n' || delimiter == '\r' {
        return Err(illegal("The delimiter cannot be a line break"));
    }
    if delimiter == '"' {
        return Err(illegal(
            "The quoteChar character and the delimiter cannot be the same ('\"')",
        ));
    }
    Ok(())
}

/// `ExtendedBufferedReader`: a reader that remembers the last char read and
/// can peek one ahead.
struct ExtendedReader<'r> {
    inner: &'r mut dyn Reader,
    buf: VecDeque<char>,
    last_char: i32,
}

impl ExtendedReader<'_> {
    fn fill(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            let mut s = String::new();
            self.inner.read_chars(&mut s, 8192)?;
            self.buf.extend(s.chars());
        }
        Ok(())
    }

    fn read(&mut self) -> io::Result<i32> {
        self.fill()?;
        self.last_char = self.buf.pop_front().map_or(EOF, |c| c as i32);
        Ok(self.last_char)
    }

    fn peek(&mut self) -> io::Result<i32> {
        self.fill()?;
        Ok(self.buf.front().map_or(EOF, |&c| c as i32))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenType {
    Invalid,
    Token,
    Eof,
    EoRecord,
}

/// `Token`.
struct Token {
    content: String,
    type_: TokenType,
    is_ready: bool,
}

impl Token {
    fn append(&mut self, c: i32) {
        // the reader yields chars, so every non-negative code is one
        self.content
            .push(char::from_u32(c as u32).unwrap_or(char::REPLACEMENT_CHARACTER));
    }
}

/// `CSVParser` over a [`Reader`] with `CSVFormat.EXCEL` and `delimiter`.
pub(crate) struct CsvParser<'r> {
    reader: ExtendedReader<'r>,
    delimiter: i32,
    is_last_token_delimiter: bool,
}

impl<'r> CsvParser<'r> {
    /// The delimiter must have passed [`validate_excel_delimiter`].
    pub(crate) fn new(reader: &'r mut dyn Reader, delimiter: char) -> Self {
        CsvParser {
            reader: ExtendedReader {
                inner: reader,
                buf: VecDeque::new(),
                last_char: UNDEFINED,
            },
            delimiter: delimiter as i32,
            is_last_token_delimiter: false,
        }
    }

    /// `nextRecord()`: the next record's values, `None` at the end.
    pub(crate) fn next_record(&mut self) -> io::Result<Option<Vec<String>>> {
        let mut record = Vec::new();
        loop {
            let mut token = Token {
                content: String::new(),
                type_: TokenType::Invalid,
                is_ready: false,
            };
            self.next_token(&mut token)?;
            match token.type_ {
                TokenType::Token | TokenType::EoRecord => record.push(token.content),
                TokenType::Eof => {
                    if token.is_ready {
                        record.push(token.content);
                    }
                }
                TokenType::Invalid => unreachable!("the lexer always sets a type"),
            }
            if token.type_ != TokenType::Token {
                break;
            }
        }
        Ok(if record.is_empty() {
            None
        } else {
            Some(record)
        })
    }

    fn is_delimiter(&mut self, c: i32) -> bool {
        self.is_last_token_delimiter = c == self.delimiter;
        self.is_last_token_delimiter
    }

    /// `readEndOfLine`: CR LF counts as one line end.
    fn read_end_of_line(&mut self, c: i32) -> io::Result<bool> {
        let mut cur = c;
        if cur == CR && self.reader.peek()? == LF {
            cur = self.reader.read()?;
        }
        Ok(cur == LF || cur == CR)
    }

    /// `Lexer.nextToken` (EXCEL: no empty-line skipping, no comments, no
    /// surrounding-space trimming).
    fn next_token(&mut self, token: &mut Token) -> io::Result<()> {
        let last_char = self.reader.last_char;
        let c = self.reader.read()?;
        let eol = self.read_end_of_line(c)?;
        if last_char == EOF || (!self.is_last_token_delimiter && c == EOF) {
            token.type_ = TokenType::Eof;
            return Ok(());
        }
        if self.is_delimiter(c) {
            token.type_ = TokenType::Token;
        } else if eol {
            token.type_ = TokenType::EoRecord;
        } else if c == QUOTE {
            self.parse_encapsulated_token(token)?;
        } else if c == EOF {
            token.type_ = TokenType::Eof;
            token.is_ready = true;
        } else {
            self.parse_simple_token(token, c)?;
        }
        Ok(())
    }

    /// `parseEncapsulatedToken`: `""` is a quote; after the closing quote,
    /// everything up to the delimiter or line end is kept (trailing data);
    /// EOF inside the quotes ends the token (lenient EOF).
    fn parse_encapsulated_token(&mut self, token: &mut Token) -> io::Result<()> {
        loop {
            let c = self.reader.read()?;
            if c == QUOTE {
                if self.reader.peek()? == QUOTE {
                    let c = self.reader.read()?;
                    token.append(c);
                } else {
                    loop {
                        let c = self.reader.read()?;
                        if self.is_delimiter(c) {
                            token.type_ = TokenType::Token;
                            return Ok(());
                        }
                        if c == EOF {
                            token.type_ = TokenType::Eof;
                            token.is_ready = true;
                            return Ok(());
                        }
                        if self.read_end_of_line(c)? {
                            token.type_ = TokenType::EoRecord;
                            return Ok(());
                        }
                        token.append(c);
                    }
                }
            } else if c == EOF {
                token.type_ = TokenType::Eof;
                token.is_ready = true;
                return Ok(());
            } else {
                token.append(c);
            }
        }
    }

    /// `parseSimpleToken`: a quote inside an unquoted token is data.
    fn parse_simple_token(&mut self, token: &mut Token, c: i32) -> io::Result<()> {
        let mut cur = c;
        loop {
            if self.read_end_of_line(cur)? {
                token.type_ = TokenType::EoRecord;
                return Ok(());
            }
            if cur == EOF {
                token.type_ = TokenType::Eof;
                token.is_ready = true;
                return Ok(());
            }
            if self.is_delimiter(cur) {
                token.type_ = TokenType::Token;
                return Ok(());
            }
            token.append(cur);
            cur = self.reader.read()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::tests_support::records;

    #[test]
    fn excel_records() {
        let r = |s| records(s, ',');
        assert_eq!(r(""), Vec::<Vec<String>>::new());
        assert_eq!(r("a,b\n"), [["a", "b"]]);
        assert_eq!(r("a,"), [["a", ""]]);
        assert_eq!(r("a\n\nb"), [["a"], [""], ["b"]]);
        assert_eq!(
            r("\"a,\"\"b\"x ,c\r\nd"),
            vec![vec!["a,\"bx ", "c"], vec!["d"]]
        );
        assert_eq!(r("a\"b,\"c"), [["a\"b", "c"]]);
        assert_eq!(r("\"open"), [["open"]]);
    }
}

/// commons-csv itself on random inputs (`tools/text/CommonsCsvProbe.java`,
/// its `lex` lines).
#[cfg(test)]
mod java_parity {
    use super::tests_support::*;

    #[test]
    fn records_match_commons_csv() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/java_csv_probe.tsv"
        );
        let probe = std::fs::read_to_string(path).unwrap();
        let mut checked = 0;
        for line in probe.lines().filter(|l| l.starts_with("lex\t")) {
            let f: Vec<&str> = line.split('\t').collect();
            let (input, delimiter, expected, err) =
                (unescape(f[1]), unescape(f[2]), unescape(f[3]), f[4]);
            assert_eq!("", err, "commons-csv failed on {input:?}");
            let delimiter = delimiter.chars().next().unwrap();
            let actual: Vec<String> = records(&input, delimiter)
                .iter()
                .map(|r| r.join("\u{1F}"))
                .collect();
            assert_eq!(
                expected,
                actual.join("\u{1E}"),
                "{input:?} with {delimiter:?}"
            );
            checked += 1;
        }
        assert_eq!(3000, checked);
    }
}

#[cfg(test)]
pub(crate) mod tests_support {
    use super::*;

    /// The probe's escaping: `\\`, `\t`, `\n`, `\r`.
    pub fn unescape(s: &str) -> String {
        let mut out = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(o) => out.push(o),
                None => out.push('\\'),
            }
        }
        out
    }

    struct Text(String);

    impl Reader for Text {
        fn read_chars(&mut self, out: &mut String, max: usize) -> io::Result<usize> {
            let end = self
                .0
                .char_indices()
                .nth(max)
                .map_or(self.0.len(), |(i, _)| i);
            let s: String = self.0.drain(..end).collect();
            out.push_str(&s);
            Ok(s.chars().count())
        }
    }

    pub fn records(s: &str, delimiter: char) -> Vec<Vec<String>> {
        let mut text = Text(s.to_string());
        let mut p = CsvParser::new(&mut text, delimiter);
        let mut out = Vec::new();
        while let Some(r) = p.next_record().unwrap() {
            out.push(r);
        }
        out
    }
}
