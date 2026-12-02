// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.csv.CSVSniffer`.

use std::collections::HashMap;

use tika_core::mime::MediaType;

use crate::csv::CSVResult;
use crate::csv::text_and_csv_parser::{csv, tsv};

const EOF: i32 = -1;
const NEW_LINE: i32 = '\n' as i32;
const CARRIAGE_RETURN: i32 = '\r' as i32;
const SPACE: i32 = ' ' as i32;
const QUOTE: i32 = '"' as i32;

const DEFAULT_MARK_LIMIT: i32 = 10000;
const DEFAULT_MIN_CONFIDENCE: f64 = 0.50;

/// `CSVSniffer`: scores each delimiter on the first `mark_limit` chars of
/// a text — how consistent the column counts are, and how many cells are
/// quoted.
#[derive(Debug, Clone)]
pub struct CSVSniffer {
    delimiters: Vec<char>,
    mark_limit: i32,
    min_confidence: f64,
}

impl CSVSniffer {
    /// `new CSVSniffer(delimiters)`: `delimiters` in the order to try them.
    pub fn new(delimiters: Vec<char>) -> Self {
        Self::with_limits(DEFAULT_MARK_LIMIT, delimiters, DEFAULT_MIN_CONFIDENCE)
    }

    /// `new CSVSniffer(markLimit, delimiters, minConfidence)`.
    pub fn with_limits(mark_limit: i32, delimiters: Vec<char>, min_confidence: f64) -> Self {
        CSVSniffer {
            delimiters,
            mark_limit,
            min_confidence,
        }
    }

    /// How many UTF-16 units [`sniff`](Self::sniff) looks at: Java reads
    /// `markLimit` chars, then resets the reader.
    pub fn mark_limit(&self) -> i32 {
        self.mark_limit
    }

    /// `sniff(reader)`, over `window`: the text's first
    /// [`mark_limit`](Self::mark_limit) chars, as Java's UTF-16 units.
    /// Sorted by confidence, highest first; ties keep the delimiters'
    /// order.
    pub fn sniff(&self, window: &[u16]) -> Vec<CSVResult> {
        let has_quote = window.contains(&(QUOTE as u16));
        let mut ret = Vec::new();
        for &delimiter in &self.delimiters {
            // a window with neither the delimiter nor a quote can only
            // give single-column rows
            let d = delimiter as u32;
            let present = d <= 0xFFFF && window.contains(&(d as u16));
            if !has_quote && !present {
                ret.push(CSVResult::new(
                    0.0,
                    media_type_for(delimiter),
                    Some(delimiter),
                ));
                continue;
            }
            ret.push(Snifflet::new(delimiter, window, self.mark_limit).sniff());
        }
        ret.sort_by(|a, b| a.compare_to(b));
        ret
    }

    /// `getBest(reader, metadata)`: the best result, or
    /// [`CSVResult::text`] below the minimum confidence.
    pub fn get_best(&self, window: &[u16]) -> CSVResult {
        let results = self.sniff(window);
        let Some(best) = results.first() else {
            return CSVResult::text();
        };
        if best.get_confidence() < self.min_confidence {
            return CSVResult::text();
        }
        // TIKA-4278: colon isn't reliable
        if results.len() > 1
            && best.get_delimiter() == Some(':')
            && (results[1].get_confidence() - best.get_confidence()).abs() < 0.0001
        {
            return results[1].clone();
        }
        best.clone()
    }
}

fn media_type_for(delimiter: char) -> MediaType {
    if delimiter == '\t' { tsv() } else { csv() }
}

/// Why a snifflet stopped reading early (Java's `EOFException`s).
enum Stop {
    /// `HitMarkLimitException`
    HitMarkLimit,
    /// `UnsurprisingEOF`: totally ignored
    Unsurprising,
    /// a plain `EOFException`: the text ended mid-quote or after line ends
    Eof,
}

/// How the main loop ended without an exception.
enum Outcome {
    /// the end of the text
    Done,
    /// a quote that cannot start a cell: score at once
    ParseException,
}

/// `Snifflet`: one delimiter's pass over the window.
struct Snifflet<'w> {
    delimiter: i32,
    buf: &'w [u16],
    mark_limit: i64,
    pos: usize,
    row_length_counts: HashMap<i32, i32>,
    col_count: i32,
    row_zero: bool,
    row_zero_empty: bool,
    encapsulated: i32,
    parse_exception: bool,
    unquoted_len: i32,
}

impl<'w> Snifflet<'w> {
    fn new(delimiter: char, buf: &'w [u16], mark_limit: i32) -> Self {
        Snifflet {
            delimiter: delimiter as i32,
            buf,
            mark_limit: mark_limit as i64,
            pos: 0,
            row_length_counts: HashMap::new(),
            col_count: 0,
            row_zero: true,
            row_zero_empty: false,
            encapsulated: 0,
            parse_exception: false,
            unquoted_len: 0,
        }
    }

    fn sniff(mut self) -> CSVResult {
        let mut last_c = -1;
        let (mut eof, mut hit_mark_limit) = (false, false);
        match self.scan(&mut last_c) {
            Ok(Outcome::ParseException) => return self.calc_result(),
            Ok(Outcome::Done) | Err(Stop::Unsurprising) => {}
            Err(Stop::HitMarkLimit) => hit_mark_limit = true,
            Err(Stop::Eof) => eof = true,
        }
        // at the mark limit, or at the end of a truncated text, the last
        // row does not count
        if !hit_mark_limit && !eof && last_c != NEW_LINE && last_c != CARRIAGE_RETURN {
            self.unquoted_len = 0;
            self.end_column();
            self.end_row();
        }
        self.calc_result()
    }

    fn scan(&mut self, last_c: &mut i32) -> Result<Outcome, Stop> {
        let mut c = self.read()?;
        while c != EOF {
            if c == QUOTE {
                self.unquoted_len = 0;
                // an unencapsulated quote in the middle of a cell
                if *last_c > -1
                    && *last_c != self.delimiter
                    && *last_c != NEW_LINE
                    && *last_c != CARRIAGE_RETURN
                {
                    self.parse_exception = true;
                    return Ok(Outcome::ParseException);
                }
                if !self.consume_quoted()? {
                    self.parse_exception = true;
                    return Ok(Outcome::ParseException);
                }
            } else if c == self.delimiter {
                self.unquoted_len = 0;
                self.end_column();
                self.consume_space_characters()?;
            } else if c == NEW_LINE || c == CARRIAGE_RETURN {
                if self.unquoted_len > 0 {
                    self.end_column();
                }
                self.unquoted_len = 0;
                self.end_row();
                self.consume_new_lines()?;
            } else {
                self.unquoted_len += 1;
            }
            *last_c = c;
            c = self.read()?;
        }
        Ok(Outcome::Done)
    }

    fn calc_result(&self) -> CSVResult {
        let delimiter = char::from_u32(self.delimiter as u32).expect("a char");
        CSVResult::new(
            self.get_confidence(),
            media_type_for(delimiter),
            Some(delimiter),
        )
    }

    fn consume_space_characters(&mut self) -> Result<(), Stop> {
        let mut c = self.read()?;
        while c == SPACE {
            c = self.read()?;
        }
        if c == EOF {
            return Err(Stop::Unsurprising);
        }
        self.unread(c);
        Ok(())
    }

    /// `consumeQuoted`: whether the cell was correctly encapsulated
    /// (`""` is an escaped quote; after the closing quote only spaces, then
    /// a delimiter or a line end).
    fn consume_quoted(&mut self) -> Result<bool, Stop> {
        let mut c = self.read()?;
        while c != EOF {
            if c == QUOTE {
                let mut next_c = self.read()?;
                if next_c == EOF {
                    self.encapsulated += 1;
                    self.end_column();
                    return Err(Stop::Unsurprising);
                } else if next_c != QUOTE {
                    self.encapsulated += 1;
                    self.end_column();
                    self.unread(next_c);
                    self.consume_space_characters()?;
                    next_c = self.read()?;
                    if next_c == EOF {
                        return Err(Stop::Unsurprising);
                    } else if next_c == NEW_LINE || next_c == CARRIAGE_RETURN {
                        self.unread(next_c);
                        return Ok(true);
                    } else if next_c != self.delimiter {
                        self.unread(next_c);
                        return Ok(false);
                    }
                    self.unread(next_c);
                    return Ok(true);
                }
            }
            c = self.read()?;
        }
        Err(Stop::Eof)
    }

    fn read(&mut self) -> Result<i32, Stop> {
        // markLimit - 1: the mark limit wins over EOF at the boundary
        if self.pos as i64 >= self.mark_limit - 1 {
            return Err(Stop::HitMarkLimit);
        }
        if self.pos >= self.buf.len() {
            return Ok(EOF);
        }
        let c = self.buf[self.pos] as i32;
        self.pos += 1;
        Ok(c)
    }

    fn unread(&mut self, c: i32) {
        if c != EOF {
            self.pos -= 1;
        }
    }

    /// `consumeNewLines`: every consecutive CR and LF.
    fn consume_new_lines(&mut self) -> Result<(), Stop> {
        let mut c = self.read()?;
        while c == NEW_LINE || c == CARRIAGE_RETURN {
            c = self.read()?;
        }
        if c == EOF {
            return Err(Stop::Eof);
        }
        self.unread(c);
        Ok(())
    }

    fn end_column(&mut self) {
        self.col_count += 1;
    }

    fn end_row(&mut self) {
        *self.row_length_counts.entry(self.col_count).or_insert(0) += 1;
        if self.row_zero && self.col_count <= 1 {
            // row zero single column: no delimiter in the first line
            self.row_zero_empty = true;
        }
        self.col_count = 0;
        self.row_zero = false;
    }

    fn get_confidence(&self) -> f64 {
        let mut confidence = 0.0;
        if self.parse_exception {
            return -1.0;
        }
        let consistency = self.calculate_column_count_consistency();
        if consistency > -1.0 {
            confidence = consistency;
        }
        // many encapsulated cells outweigh inconsistent column counts
        let mut encapsulated_bonus = 0.0;
        if self.encapsulated > 0 {
            encapsulated_bonus = 1.0 - (1.0 / (self.encapsulated as f64).powf(0.2));
        }
        (confidence + encapsulated_bonus).min(1.0)
    }

    fn calculate_column_count_consistency(&self) -> f64 {
        let mut max = -1;
        let mut total_rows = 0;
        // the most common row length with at least one delimiter
        for (&num_cols, &count) in &self.row_length_counts {
            if num_cols > 1 && count > max {
                max = count;
            }
            total_rows += count;
        }
        if max < 0 || total_rows < 3 {
            return 0.0;
        }
        if self.row_zero_empty {
            // TIKA-4278: no delimiter in row zero is not credible
            return 0.0;
        }
        let consistency = max as f64 / total_rows as f64;
        (1.0 - (1.0 / (total_rows as f64).powf(0.3))) * consistency
    }
}
