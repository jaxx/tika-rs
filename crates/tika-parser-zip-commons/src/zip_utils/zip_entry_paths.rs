// SPDX-License-Identifier: Apache-2.0

//! `ZipEntryPaths`: the URI references one entry of a zip package makes to
//! another (an EPUB manifest's hrefs, an OPC relationship's targets),
//! resolved as `java.net.URI` resolves them.

use tika_core::java::nio::charset::Charset;

/// `resolve(from, reference)`: the name of the entry `reference` points
/// to, resolved against the entry `from` (RFC 3986, section 5.2) and
/// percent-decoded as a URI path, without the leading slash. A `+` stays a
/// `+`. A reference that is not a valid URI (one with a raw space) is
/// taken as a literal path; `from` is always literal. `None` for a
/// reference with a scheme or an authority, one without a path, or one
/// that leads above the package root.
pub fn resolve(from: Option<&str>, reference: Option<&str>) -> Option<String> {
    let (from, reference) = (from?, reference?);
    let r = uri(java_trim(reference))?;
    if r.scheme || r.authority || r.path.is_empty() {
        return None;
    }
    let base = if from.starts_with('/') {
        from.to_string()
    } else {
        format!("/{from}")
    };
    let base = parse(&quote_path(&base)).ok()?;
    let raw = if r.path.starts_with('/') {
        r.path
    } else {
        // resolvePath: the base up to its last slash, then the reference
        let merged = match base.path.rfind('/') {
            Some(i) => format!("{}{}", &base.path[..=i], r.path),
            None => r.path,
        };
        normalize(&merged)
    };
    let path = decode(&normalize(&raw));
    if !path.starts_with('/') || path == "/.." || path.starts_with("/../") {
        return None;
    }
    Some(path[1..].to_string())
}

/// `String.trim()`: drops leading and trailing chars up to U+0020.
fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

/// The parts of a parsed URI `resolve` uses.
struct Uri {
    scheme: bool,
    authority: bool,
    /// the raw (still escaped) path
    path: String,
}

/// `uri(s)`: `new URI(s)`, or, if that does not parse, the path-only
/// `new URI(null, null, s, null)` (which quotes what is illegal).
fn uri(s: &str) -> Option<Uri> {
    parse(s).or_else(|()| parse(&quote_path(s))).ok()
}

const UNRESERVED_MARKS: &str = "-_.!~*'()";
const PUNCT: &str = ",;:$&+=";
const RESERVED: &str = ";/?:@&=+$,[]";

/// RFC 2396 "other": a non-ASCII char that is neither a control nor a
/// space char.
fn is_other(c: char) -> bool {
    !c.is_ascii() && !c.is_control() && !c.is_whitespace()
}

fn is_unreserved(c: char) -> bool {
    c.is_ascii_alphanumeric() || UNRESERVED_MARKS.contains(c)
}

fn is_path_char(c: char) -> bool {
    is_unreserved(c) || PUNCT.contains(c) || c == '/' || c == '@' || is_other(c)
}

fn is_uric(c: char) -> bool {
    is_unreserved(c) || RESERVED.contains(c) || is_other(c)
}

/// Checks `s` against `allowed`, `%` only as an escape of two hex digits.
fn check_chars(s: &str, allowed: impl Fn(char) -> bool) -> Result<(), ()> {
    let b = s.as_bytes();
    let mut i = 0;
    for (pos, c) in s.char_indices() {
        if pos < i {
            continue;
        }
        if c == '%' {
            if pos + 2 < b.len() && b[pos + 1].is_ascii_hexdigit() && b[pos + 2].is_ascii_hexdigit()
            {
                i = pos + 3;
                continue;
            }
            return Err(());
        }
        if !allowed(c) {
            return Err(());
        }
    }
    Ok(())
}

/// `new URI(s)` for what `resolve` needs: the scheme and authority found,
/// every component's characters checked.
fn parse(s: &str) -> Result<Uri, ()> {
    let mut rest = s;
    let mut scheme = false;
    // a ':' before any of "/?#" ends a scheme
    if let Some(p) = s
        .find([':', '/', '?', '#'])
        .filter(|&p| s.as_bytes()[p] == b':')
    {
        let name = &s[..p];
        let mut chars = name.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
        if !valid {
            return Err(());
        }
        scheme = true;
        rest = &s[p + 1..];
        if rest.is_empty() {
            // "Expected scheme-specific part"
            return Err(());
        }
    }
    let (before_fragment, fragment) = match rest.find('#') {
        Some(i) => (&rest[..i], Some(&rest[i + 1..])),
        None => (rest, None),
    };
    if let Some(f) = fragment {
        check_chars(f, is_uric)?;
    }
    if scheme && !before_fragment.starts_with('/') {
        // opaque: no path
        check_chars(before_fragment, is_uric)?;
        return Ok(Uri {
            scheme,
            authority: false,
            path: String::new(),
        });
    }
    let (hier, query) = match before_fragment.find('?') {
        Some(i) => (&before_fragment[..i], Some(&before_fragment[i + 1..])),
        None => (before_fragment, None),
    };
    if let Some(q) = query {
        check_chars(q, is_uric)?;
    }
    let mut authority = false;
    let mut path = hier;
    if let Some(after) = hier.strip_prefix("//") {
        let end = after.find('/').unwrap_or(after.len());
        authority = end > 0;
        path = &after[end..];
    }
    check_chars(path, is_path_char)?;
    Ok(Uri {
        scheme,
        authority,
        path: path.to_string(),
    })
}

/// The path quoting of `new URI(null, null, path, null)`: every char but
/// the legal path chars percent-encoded as UTF-8, `%` always.
fn quote_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if is_path_char(c) {
            out.push(c);
        } else {
            let mut buf = [0u8; 4];
            for b in c.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

/// `URI.normalize` of a path: `.` segments dropped, each `seg/..` pair
/// removed, repeated slashes collapsed; a leading `..` stays.
fn normalize(path: &str) -> String {
    let absolute = path.starts_with('/');
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let ends_with_slash = path.ends_with('/');
    let mut stack: Vec<&str> = Vec::new();
    let mut trailing = ends_with_slash;
    for (i, p) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        if *p == "." {
            if last {
                trailing = true;
            }
            continue;
        }
        if *p == ".." && stack.last().is_some_and(|t| *t != "..") {
            stack.pop();
            if last {
                trailing = true;
            }
            continue;
        }
        stack.push(p);
        if last {
            trailing = ends_with_slash;
        }
    }
    let mut out = String::new();
    if absolute {
        out.push('/');
    }
    out.push_str(&stack.join("/"));
    if trailing && !stack.is_empty() {
        out.push('/');
    }
    out
}

/// `URI.getPath()`'s decoding: each run of escapes is UTF-8 (malformed
/// input replaced).
fn decode(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let mut bytes = Vec::new();
            while i + 2 < b.len() && b[i] == b'%' {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(v) => bytes.push(v),
                    Err(_) => break,
                }
                i += 3;
            }
            out.push_str(&utf8(&bytes));
        } else {
            let c = s[i..].chars().next().expect("in bounds");
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

fn utf8(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => Charset::for_name("UTF-8")
            .ok()
            .and_then(|c| c.decode(bytes))
            .unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned()),
    }
}
