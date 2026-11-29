// SPDX-License-Identifier: Apache-2.0

//! Port of `AdaptiveProbe`: an encoding-detection probe sized by content,
//! not raw bytes. A fixed raw window starves the detectors when a page
//! leads with a big `<head>` or inline script; this reads on until about
//! `content_target` bytes of tag-stripped content are in, up to
//! `raw_cap` raw bytes. UTF-16/32 register no ASCII tags, so they stop at
//! `content_target` raw bytes.

use std::io;

use tika_core::io::TikaInputStream;
use tika_core::java::io::InputStream;

use crate::html_byte_stripper::{Cursor, strip_tags_resume};
use crate::read_fully;

/// The default content target.
pub const DEFAULT_CONTENT_TARGET: usize = 16384;
/// The default ceiling on raw bytes read.
pub const DEFAULT_RAW_CAP: usize = 524288;

/// `read(tis, contentTarget, rawCap)`: reads until the stripped content
/// reaches `content_target`, the raw bytes `raw_cap`, or the end, and
/// resets the stream. Returns the raw bytes read.
pub fn read(
    tis: &mut TikaInputStream,
    content_target: usize,
    raw_cap: usize,
) -> io::Result<Vec<u8>> {
    tis.mark(raw_cap);
    let result = read_marked(tis, content_target, raw_cap);
    tis.reset()?;
    result
}

fn read_marked(
    tis: &mut TikaInputStream,
    content_target: usize,
    raw_cap: usize,
) -> io::Result<Vec<u8>> {
    // grown on demand: most probes are far below the cap
    let cap = raw_cap.min(content_target);
    let mut buf = vec![0u8; cap];
    let mut strip_dst = vec![0u8; cap];
    // resumable: each byte is scanned once
    let mut cursor = Cursor::new();
    let mut total = 0;
    while total < raw_cap {
        let want = (raw_cap - total).min(content_target);
        if total + want > buf.len() {
            let new_cap = raw_cap.min((buf.len() * 2).max(total + want));
            buf.resize(new_cap, 0);
            strip_dst.resize(new_cap, 0);
        }
        let n = read_fully(tis, &mut buf[total..total + want])?;
        total += n;
        let eof = n < want;
        strip_tags_resume(&buf[..total], &mut strip_dst, &mut cursor, eof);
        let content = if cursor.tag_count() > 0 {
            cursor.content_length()
        } else {
            total
        };
        if content >= content_target || eof {
            break;
        }
    }
    buf.truncate(total);
    Ok(buf)
}
