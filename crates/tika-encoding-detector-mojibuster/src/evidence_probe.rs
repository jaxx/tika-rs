// SPDX-License-Identifier: Apache-2.0

//! Port of `EvidenceProbe`: an encoding-detection probe with evidence from
//! past the [`adaptive_probe`](crate::adaptive_probe) prefix.
//!
//! A document whose first non-ASCII byte is past the prefix (an email with
//! long ASCII headers, a log, a CSV) gives the detectors nothing. When the
//! prefix is not decisive, this scans on, takes windows around each byte
//! from 0x80 up and around the 7-bit signatures of ISO-2022 (`ESC $`,
//! SO/SI), HZ (`~{`) and UTF-7 (`+...-`), and appends them to the prefix,
//! each after a `'\n'`. A prefix with a BOM, a NUL or an ISO-2022 escape
//! is evidence enough.
//!
//! - The scan stops at [`STOP_HIGH`] high bytes or [`STOP_UTF8`] clean
//!   UTF-8 sequences, at the end, or at the cap: [`FILE_SCAN_CAP`] bytes
//!   when the stream's length is known, else [`STREAM_SCAN_CAP`] (a
//!   passthrough stream buffers what the mark covers).
//! - Evidence is used only if the scan stopped, is clean UTF-8, has at
//!   least [`ACCEPT_HIGH`] high bytes, or is signatures only with no high
//!   byte; else the prefix is returned as it is.
//! - Signature windows stop after [`SIG_BUDGET`] bytes of them.
//!
//! Windows start after two ASCII bytes and end at two ASCII bytes, so no
//! multi-byte character is cut (DBCS trail bytes can be ASCII-range);
//! touching windows merge; a signature window runs to its closing marker,
//! at most [`SIG_MAX`] bytes.

use std::io::{self, Read};

use tika_core::detect::BomDetector;
use tika_core::io::TikaInputStream;
use tika_core::java::io::InputStream;

use crate::{adaptive_probe, read_fully};

/// `EncodingProbeCache` kind of this probe.
pub const KIND: &str = "evidence";

pub const FILE_SCAN_CAP: u64 = 16 << 20;
pub const STREAM_SCAN_CAP: u64 = 1 << 20;
pub const STOP_HIGH: usize = 50;
pub const STOP_UTF8: usize = 16;
pub const ACCEPT_HIGH: usize = 8;
pub const WINDOW: usize = 32;
pub const MAX_WINDOW: usize = 256;
pub const ALIGN_BACK: usize = 256;
pub const SIG_MAX: usize = 8192;
/// base64 and binary are full of false 7-bit signatures; high-byte windows
/// are bounded by [`STOP_HIGH`]
pub const SIG_BUDGET: usize = 32 * 1024;

const CHUNK: usize = 64 * 1024;
/// the longest reach of one window past its trigger byte (a signature run
/// and a window)
const LOOKAHEAD: usize = 12 * 1024;
const LOOKBACK: usize = ALIGN_BACK + WINDOW + 16;

/// The second bytes of an ISO-2022 escape signature.
const ESC_SECOND: &[u8] = b"$()*+.NO";

/// The first bytes [`sig_end`] can match.
fn is_sig_start(b: u8) -> bool {
    matches!(b, 0x1B | 0x0E | b'~' | b'+')
}

fn is_base64(x: u8) -> bool {
    x.is_ascii_alphanumeric() || x == b'+' || x == b'/'
}

fn is_high(x: u8) -> bool {
    x >= 0x80
}

/// `read(tis, contentTarget, rawCap)`: the probe; the stream position is
/// unchanged. `content_target` and `raw_cap` size the prefix as in
/// [`adaptive_probe::read`].
pub fn read(
    tis: &mut TikaInputStream,
    content_target: usize,
    raw_cap: usize,
) -> io::Result<Vec<u8>> {
    let cap = if tis.has_reliable_length() {
        FILE_SCAN_CAP
    } else {
        STREAM_SCAN_CAP
    };
    Ok(scan(tis, content_target, raw_cap, cap)?.probe)
}

/// `EvidenceProbe.Result`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanResult {
    pub probe: Vec<u8>,
    /// The end of the scan, in bytes from the mark.
    pub read: u64,
}

/// `scan(tis, contentTarget, rawCap, scanCap)`.
pub fn scan(
    tis: &mut TikaInputStream,
    content_target: usize,
    raw_cap: usize,
    scan_cap: u64,
) -> io::Result<ScanResult> {
    let prefix = adaptive_probe::read(tis, content_target, raw_cap)?;
    let pl = prefix.len();
    let mut r = ScanResult {
        probe: prefix,
        read: pl as u64,
    };
    let prefix = &r.probe;
    if pl == 0 || has_bom_or_nul(prefix) {
        return Ok(r);
    }
    let mut st = Tally::default();
    st.add(prefix);
    if st.decisive() || has_iso2022_escape(prefix) {
        return Ok(r);
    }
    if pl as u64 >= scan_cap || (tis.has_reliable_length() && tis.get_length()? <= pl as i64) {
        return Ok(r);
    }
    st.sigs = count_sigs(prefix);

    // Java: an int cap
    let cap = usize::try_from(scan_cap).unwrap_or(usize::MAX);
    let mut sc = Scanner::new(prefix, cap);
    tis.mark(cap);
    let outcome = (|| -> io::Result<Option<Vec<u8>>> {
        io::copy(&mut tis.by_ref().take(pl as u64), &mut io::sink())?;
        let stopped = sc.extract(tis, &mut st)?;
        if sc.windows == 0 {
            return Ok(None);
        }
        let utf8_clean = st.utf8 > 0 && st.utf8_bad == 0;
        if !stopped && st.high < ACCEPT_HIGH && !utf8_clean && !(st.high == 0 && st.sigs > 0) {
            return Ok(None);
        }
        Ok(Some(std::mem::take(&mut sc.out)))
    })();
    tis.reset()?;
    r.read = sc.pos as u64;
    if let Some(ev) = outcome? {
        r.probe.extend_from_slice(&ev);
    }
    Ok(r)
}

fn has_bom_or_nul(p: &[u8]) -> bool {
    BomDetector::bom_length(p) > 0 || p.contains(&0)
}

fn has_iso2022_escape(p: &[u8]) -> bool {
    p.windows(2)
        .any(|w| w[0] == 0x1B && (w[1] == b'$' || w[1] == b'('))
}

fn count_sigs(p: &[u8]) -> usize {
    let hi = p.len();
    let mut n = 0;
    let mut i = 0;
    while i < hi {
        if is_sig_start(p[i]) {
            match sig_end(p, 0, i, hi) {
                SigEnd::End(e) => {
                    n += 1;
                    i = e;
                    continue;
                }
                SigEnd::SkipTo(j) => {
                    // Java: i = j - 1, then i++
                    i = j;
                    continue;
                }
                SigEnd::None => {}
            }
        }
        i += 1;
    }
    n
}

/// What [`sig_end`] found at an offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SigEnd {
    /// a signature, ending (exclusive, absolute) here (Java: `> 0`)
    End(usize),
    /// none (Java: `-1`)
    None,
    /// a failed UTF-7 candidate whose base64 run ends here, to skip
    /// instead of rescanning from each inner '+' (Java: `-(j + 2)`)
    SkipTo(usize),
}

/// `sigEnd(b, base, i, hi)`: the 7-bit signature starting at absolute
/// offset `i` of `b` (whose index 0 is offset `base`), bounded by `hi`.
fn sig_end(b: &[u8], base: usize, i: usize, hi: usize) -> SigEnd {
    let at = |k: usize| b[k - base];
    let c = at(i);
    if c == 0x1B && i + 1 < hi && ESC_SECOND.contains(&at(i + 1)) {
        let mut j = i + 2;
        while j + 1 < hi && j < i + SIG_MAX {
            if (at(j) == 0x1B && at(j + 1) == b'(') || at(j) == 0x0F {
                return SigEnd::End(hi.min(j + 3));
            }
            j += 1;
        }
        return SigEnd::End(hi.min(i + SIG_MAX));
    }
    if c == 0x0E {
        let mut j = i + 1;
        while j < hi && j < i + SIG_MAX {
            if at(j) == 0x0F {
                return SigEnd::End(j + 1);
            }
            j += 1;
        }
        return SigEnd::End(hi.min(i + SIG_MAX));
    }
    if c == b'~' && i + 1 < hi && at(i + 1) == b'{' {
        let mut j = i + 2;
        while j + 1 < hi && j < i + SIG_MAX {
            if at(j) == b'~' && at(j + 1) == b'}' {
                return SigEnd::End(j + 2);
            }
            j += 1;
        }
        return SigEnd::End(hi.min(i + SIG_MAX));
    }
    if c == b'+' {
        let mut j = i + 1;
        while j < hi && j < i + MAX_WINDOW && is_base64(at(j)) {
            j += 1;
        }
        // at least two base64 bytes
        if j - i > 2 && j < hi && at(j) == b'-' {
            return SigEnd::End(j + 1);
        }
        return if j > i + 1 {
            SigEnd::SkipTo(j)
        } else {
            SigEnd::None
        };
    }
    SigEnd::None
}

/// High-byte and UTF-8 sequence counts.
#[derive(Debug, Default)]
struct Tally {
    high: usize,
    utf8: usize,
    utf8_bad: usize,
    sigs: usize,
}

impl Tally {
    fn decisive(&self) -> bool {
        (self.utf8 >= STOP_UTF8 && self.utf8_bad == 0) || self.high >= STOP_HIGH
    }

    fn add(&mut self, b: &[u8]) {
        let e = b.len();
        let mut i = 0;
        while i < e {
            let x = b[i];
            if x < 0x80 {
                i += 1;
                continue;
            }
            let len = match x {
                0xC2..=0xDF => 2,
                0xE0..=0xEF => 3,
                0xF0..=0xF4 => 4,
                _ => 0,
            };
            let mut ok =
                len > 0 && i + len <= e && b[i + 1..i + len].iter().all(|&c| c & 0xC0 == 0x80);
            if ok && len == 3 {
                let y = b[i + 1];
                ok = !((x == 0xE0 && y < 0xA0) || (x == 0xED && y > 0x9F));
            }
            if ok && len == 4 {
                let y = b[i + 1];
                ok = !((x == 0xF0 && y < 0x90) || (x == 0xF4 && y > 0x8F));
            }
            if ok {
                self.utf8 += 1;
                self.high += len;
                i += len;
            } else {
                self.utf8_bad += 1;
                self.high += 1;
                i += 1;
            }
        }
    }
}

/// A sliding buffer over the stream past the prefix; offsets are absolute
/// from the mark.
struct Scanner {
    cap: usize,
    lo: usize,
    buf: Vec<u8>,
    /// the absolute offset of `buf[0]`
    base: usize,
    /// the absolute end of the valid bytes in `buf`
    end: usize,
    eof: bool,
    out: Vec<u8>,
    windows: usize,
    pos: usize,
    sig_bytes: usize,
}

impl Scanner {
    fn new(prefix: &[u8], cap: usize) -> Self {
        // the first window may reach back across the prefix end
        let keep = prefix.len().min(LOOKBACK);
        let mut buf = vec![0u8; (CHUNK + LOOKAHEAD + LOOKBACK).max(keep)];
        buf[..keep].copy_from_slice(&prefix[prefix.len() - keep..]);
        Scanner {
            cap,
            lo: prefix.len(),
            buf,
            base: prefix.len() - keep,
            end: prefix.len(),
            eof: false,
            out: Vec::new(),
            windows: 0,
            pos: 0,
            sig_bytes: 0,
        }
    }

    fn at(&self, i: usize) -> u8 {
        self.buf[i - self.base]
    }

    /// Buffers bytes up to `up_to` unless the end or the cap comes first,
    /// keeping those from `keep_from` on.
    fn fill(
        &mut self,
        tis: &mut TikaInputStream,
        up_to: usize,
        keep_from: usize,
    ) -> io::Result<()> {
        if self.eof || self.end >= up_to {
            return Ok(());
        }
        let shift = keep_from - self.base;
        if shift > 0 {
            self.buf.copy_within(shift..self.end - self.base, 0);
            self.base = keep_from;
        }
        while !self.eof && self.end - self.base < self.buf.len() {
            let want =
                (self.buf.len() - (self.end - self.base)).min(self.cap.saturating_sub(self.end));
            if want == 0 {
                self.eof = true;
                break;
            }
            let from = self.end - self.base;
            let n = read_fully(tis, &mut self.buf[from..from + want])?;
            self.end += n;
            if n < want {
                self.eof = true;
            }
        }
        Ok(())
    }

    /// The windows over `[lo, cap)`; `true` when the tally became
    /// decisive.
    fn extract(&mut self, tis: &mut TikaInputStream, st: &mut Tally) -> io::Result<bool> {
        let mut prev_end = self.lo;
        let mut i = self.lo;
        let mut last_end: Option<usize> = None;
        loop {
            let mut sig: Option<usize> = None;
            loop {
                if !self.eof && i + LOOKAHEAD >= self.end {
                    let keep_from = self.base.max(i.saturating_sub(LOOKBACK));
                    self.fill(tis, i + LOOKAHEAD + 1, keep_from)?;
                }
                if i >= self.end {
                    self.pos = self.end;
                    return Ok(false);
                }
                let lim = if self.eof {
                    self.end
                } else {
                    self.end.saturating_sub(LOOKAHEAD)
                };
                i = self.skip_plain(i, lim, self.sig_bytes < SIG_BUDGET);
                if i >= lim {
                    continue;
                }
                if is_high(self.at(i)) {
                    break;
                }
                if self.sig_bytes >= SIG_BUDGET {
                    i += 1;
                    continue;
                }
                match sig_end(&self.buf, self.base, i, self.end) {
                    SigEnd::End(e) => {
                        sig = Some(e);
                        break;
                    }
                    SigEnd::SkipTo(j) => i = j,
                    SigEnd::None => i += 1,
                }
            }
            let mut start = prev_end.max(i.saturating_sub(WINDOW));
            while start > prev_end && is_high(self.at(start - 1)) {
                start -= 1;
            }
            let floor_base = if self.windows == 0 {
                self.lo.saturating_sub(ALIGN_BACK).max(self.base)
            } else {
                prev_end
            };
            let mut s = start;
            let floor = floor_base.max(start.saturating_sub(ALIGN_BACK));
            while s > floor && !self.after_two_ascii(s) {
                s -= 1;
            }
            if (s == prev_end && self.windows > 0) || self.after_two_ascii(s) {
                start = s;
            }
            let mut w_end = if let Some(e) = sig {
                st.sigs += 1;
                self.end.min(e + WINDOW)
            } else {
                let mut k = i + 1;
                let mut we = i + WINDOW + 1;
                while k < self.end && k < we && k - start < MAX_WINDOW {
                    if is_high(self.at(k)) {
                        we = k + WINDOW + 1;
                    }
                    k += 1;
                }
                we.min(self.end)
            };
            while w_end < self.end
                && w_end - start < MAX_WINDOW + 1024
                && (is_high(self.at(w_end - 1)) || is_high(self.at(w_end - 2)))
            {
                w_end += 1;
            }
            // a separator inside a 7-bit run, or between a lead byte and
            // its trail, corrupts decoding: touching windows merge
            match last_end {
                Some(le) if self.windows > 0 && start <= le => {
                    let (a, b) = (le - self.base, w_end - self.base);
                    self.out.extend_from_slice(&self.buf[a..b]);
                }
                _ => {
                    let (a, b) = (start - self.base, w_end - self.base);
                    self.out.push(b'\n');
                    self.out.extend_from_slice(&self.buf[a..b]);
                    self.windows += 1;
                }
            }
            st.add(&self.buf[start - self.base..w_end - self.base]);
            if sig.is_some() {
                self.sig_bytes += w_end - start;
            }
            last_end = Some(w_end);
            prev_end = w_end;
            i = w_end;
            if st.decisive() {
                self.pos = w_end;
                return Ok(true);
            }
        }
    }

    /// `skipPlain`: the first offset in `[i, lim)` holding a high byte or,
    /// with `sigs`, where a signature may start; `lim` or beyond if none.
    /// (Java tests eight bytes at a time; this gives the same offsets.)
    fn skip_plain(&self, i: usize, lim: usize, sigs: bool) -> usize {
        let mut k = i;
        loop {
            while k < lim && !is_high(self.at(k)) && !(sigs && is_sig_start(self.at(k))) {
                k += 1;
            }
            if k >= lim || is_high(self.at(k)) {
                return k;
            }
            match self.next_after_non_signature(k) {
                Some(next) => k = next,
                None => return k,
            }
        }
    }

    /// `nextAfterNonSignature`: where [`sig_end`] would send the scan from
    /// `k` when no signature starts there (`k + 1`, or past a failed UTF-7
    /// run); `None` if one may start there.
    fn next_after_non_signature(&self, k: usize) -> Option<usize> {
        let c = self.at(k);
        if c == 0x0E {
            return None;
        }
        if k + 1 >= self.end {
            return Some(k + 1);
        }
        let n = self.at(k + 1);
        if c == b'~' {
            return if n == b'{' { None } else { Some(k + 1) };
        }
        if c == b'+' {
            let mut j = k + 1;
            while j < self.end && j < k + MAX_WINDOW && is_base64(self.at(j)) {
                j += 1;
            }
            if j - k > 2 && j < self.end && self.at(j) == b'-' {
                return None;
            }
            return Some(if j > k + 1 { j } else { k + 1 });
        }
        if ESC_SECOND.contains(&n) {
            None
        } else {
            Some(k + 1)
        }
    }

    fn after_two_ascii(&self, s: usize) -> bool {
        s == 0 || (!is_high(self.at(s - 1)) && (s < 2 || !is_high(self.at(s - 2))))
    }
}
