// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.StreamGobbler`.

use std::io::{BufRead, BufReader, Read};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::java::lang::new_string_utf8;
use crate::sax::utf16_prefix;

/// Maximum characters (UTF-16 units) kept of one line: a process writing
/// gigabytes without a newline must not exhaust memory.
const MAX_LINE_LENGTH: usize = 1_000_000;

/// A UTF-16 unit is at most three UTF-8 bytes, so this many bytes always
/// hold the first [`MAX_LINE_LENGTH`] units of a line.
const MAX_LINE_BYTES: usize = 3 * MAX_LINE_LENGTH;

/// What a [`StreamGobbler`] has read so far.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gobbled {
    lines: Vec<String>,
    stream_length: i64,
    is_truncated: bool,
}

impl Gobbled {
    /// `getLines()`.
    pub fn get_lines(&self) -> &[String] {
        &self.lines
    }

    /// `getStreamLength()`: characters read (UTF-16 units, line breaks not
    /// counted).
    pub fn get_stream_length(&self) -> i64 {
        self.stream_length
    }

    /// `getIsTruncated()`.
    pub fn get_is_truncated(&self) -> bool {
        self.is_truncated
    }
}

fn units(s: &str) -> i64 {
    s.encode_utf16().count() as i64
}

/// `StreamGobbler`: drains a stream (a process's stdout or stderr) as
/// UTF-8 lines, keeping at most `max_buffer_length` characters of them
/// (none when negative). Its state is shared, so it can be read while
/// [`run`](Self::run) is still going on another thread.
#[derive(Debug, Clone)]
pub struct StreamGobbler {
    max_buffer_length: i32,
    state: Arc<Mutex<Gobbled>>,
}

impl StreamGobbler {
    pub fn new(max_buffer_length: i32) -> Self {
        StreamGobbler {
            max_buffer_length,
            state: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, Gobbled> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A copy of what has been read so far.
    pub fn snapshot(&self) -> Gobbled {
        self.state().clone()
    }

    /// `run()`: reads `is` to its end (or a read failure).
    pub fn run(&self, is: impl Read) {
        let mut r = BufReader::new(is);
        while let Ok(Some(line)) = self.read_line_bounded(&mut r) {
            let mut state = self.state();
            let line_length = units(&line);
            if self.max_buffer_length >= 0 {
                let max = i64::from(self.max_buffer_length);
                if state.stream_length + line_length > max {
                    // Java casts the length read so far to int
                    let len = self
                        .max_buffer_length
                        .wrapping_sub(state.stream_length as i32);
                    if len > 0 {
                        state.is_truncated = true;
                        // Java's substring may split a surrogate pair; the
                        // pair is left out
                        let truncated = utf16_prefix(&line, len as usize).to_string();
                        state.lines.push(truncated);
                    }
                } else {
                    state.lines.push(line);
                }
            }
            state.stream_length += line_length;
        }
    }

    /// One line without its terminator (`\n`, `\r` or `\r\n`); `None` at
    /// the end. Characters past [`MAX_LINE_LENGTH`] are read and dropped.
    fn read_line_bounded(&self, r: &mut impl BufRead) -> std::io::Result<Option<String>> {
        let mut bytes = Vec::new();
        let mut discarding = false;
        let mut read_any = false;
        loop {
            let buf = r.fill_buf()?;
            if buf.is_empty() {
                break;
            }
            let end = buf.iter().position(|&b| b == b'\n' || b == b'\r');
            let take = end.unwrap_or(buf.len());
            if take > 0 {
                read_any = true;
            }
            let room = MAX_LINE_BYTES.saturating_sub(bytes.len());
            if take > room {
                discarding = true;
            }
            bytes.extend_from_slice(&buf[..take.min(room)]);
            let Some(end) = end else {
                r.consume(take);
                continue;
            };
            let cr = buf[end] == b'\r';
            r.consume(end + 1);
            if cr {
                // peek for \r\n
                if r.fill_buf()?.first() == Some(&b'\n') {
                    r.consume(1);
                }
            }
            return Ok(Some(self.decode(&bytes, discarding)));
        }
        if !read_any {
            return Ok(None);
        }
        Ok(Some(self.decode(&bytes, discarding)))
    }

    fn decode(&self, bytes: &[u8], discarding: bool) -> String {
        let line = new_string_utf8(bytes);
        if discarding || units(&line) > MAX_LINE_LENGTH as i64 {
            self.state().is_truncated = true;
            return utf16_prefix(&line, MAX_LINE_LENGTH).to_string();
        }
        line
    }
}
