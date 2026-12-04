// SPDX-License-Identifier: Apache-2.0

//! Port of `JsCompat.java`: the JavaScript string semantics the port
//! depends on. JS `\s` and `trim()` include NBSP and the Unicode space
//! separators; the regexes here spell them with [`S`]/[`NS`].

use std::sync::LazyLock;

use regex::Regex;

/// JS `\s`'s characters, for regex classes.
pub(crate) const WS_CHARS: &str = "\\t\\n\\x0B\\x0C\\r \\x{A0}\\x{1680}\\x{2000}-\\x{200A}\\x{2028}\\x{2029}\\x{202F}\\x{205F}\\x{3000}\\x{FEFF}";

/// JS `\s` as a regex class.
pub(crate) static S: LazyLock<String> = LazyLock::new(|| format!("[{WS_CHARS}]"));
/// JS `\S` as a regex class.
pub(crate) static NS: LazyLock<String> = LazyLock::new(|| format!("[^{WS_CHARS}]"));

pub(crate) static WS_RUN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("{}+", *S)).unwrap());
static WS_ANY: LazyLock<Regex> = LazyLock::new(|| Regex::new(&S).unwrap());
static SCHEME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^[A-Za-z][A-Za-z0-9+.\\-]*:").unwrap());

/// JS whitespace (`\s`).
pub(crate) fn is_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// JS `String.prototype.trim`.
pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(is_ws)
}

/// JS truthiness of a string: present and not empty.
pub(crate) fn truthy(s: Option<&str>) -> bool {
    s.is_some_and(|s| !s.is_empty())
}

/// `toLowerCase(Locale.ROOT)`.
pub(crate) fn lower(s: &str) -> String {
    s.to_lowercase()
}

pub(crate) fn remove_whitespace(s: &str) -> String {
    WS_ANY.replace_all(s, "").into_owned()
}

/// JS `str.split(regex).length`: trailing empty strings count.
pub(crate) fn split_length(s: &str, p: &Regex) -> usize {
    p.split(s).count()
}

/// JS `parseInt(s, 10)`; NaN when there is no leading integer.
pub(crate) fn parse_int(s: &str) -> f64 {
    let t = trim(s);
    let mut chars = t.chars().peekable();
    let mut neg = false;
    if let Some(&c) = chars.peek()
        && (c == '+' || c == '-')
    {
        neg = c == '-';
        chars.next();
    }
    let mut v = 0f64;
    let mut digits = 0;
    while let Some(&c) = chars.peek()
        && c.is_ascii_digit()
    {
        v = v * 10.0 + f64::from(c as u8 - b'0');
        digits += 1;
        chars.next();
    }
    if digits == 0 {
        f64::NAN
    } else if neg {
        -v
    } else {
        v
    }
}

/// JS truthiness of a number.
pub(crate) fn truthy_number(d: f64) -> bool {
    d != 0.0 && !d.is_nan()
}

/// Approximates WHATWG `new URL(str)` succeeding.
pub(crate) fn is_absolute_url(str: &str) -> bool {
    let s = strip_url(str);
    if !SCHEME.is_match(&s) {
        return false;
    }
    let colon = s.find(':').unwrap_or(0);
    let scheme = lower(&s[..colon]);
    if is_special(&scheme) && scheme != "file" {
        let rest = s[colon + 1..].trim_start_matches(['/', '\\']);
        return rest.chars().next().is_some_and(|c| !"/?#".contains(c));
    }
    true
}

/// RFC 3986 appendix B.
static URL_PARTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("(?s)^(?:([^:/?#]+):)?(?://([^/?#]*))?([^?#]*)(?:\\?([^#]*))?(?:#(.*))?").unwrap()
});
static VALID_SCHEME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^[A-Za-z][A-Za-z0-9+.\\-]*\\z").unwrap());
static WINDOWS_DRIVE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^/([A-Za-z])[|:](/|\\z)").unwrap());

/// A reference's components; `None` is absent, as distinct from empty.
struct Url {
    scheme: Option<String>,
    authority: Option<String>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

fn split(s: &str) -> Url {
    let m = URL_PARTS.captures(s).expect("every part is optional");
    let group = |i: usize| m.get(i).map(|g| g.as_str().to_string());
    let scheme = group(1);
    if let Some(sc) = &scheme
        && !VALID_SCHEME.is_match(sc)
    {
        // not a scheme after all (e.g. "\u{200B}https://..."): the whole
        // thing is a relative path
        let r = format!("./{s}");
        let rel = URL_PARTS.captures(&r).expect("every part is optional");
        let g = |i: usize| rel.get(i).map(|g| g.as_str().to_string());
        return Url {
            scheme: None,
            authority: None,
            path: g(3).unwrap_or_default()[2..].to_string(),
            query: g(4),
            fragment: g(5),
        };
    }
    Url {
        scheme: scheme.map(|s| lower(&s)),
        authority: group(2),
        path: group(3).unwrap_or_default(),
        query: group(4),
        fragment: group(5),
    }
}

/// Approximates WHATWG `new URL(rel, base).href`: RFC 3986 resolution,
/// keeping empty path segments, and WHATWG's percent-encoding and
/// host/port/path normalization. `None` where WHATWG would throw.
pub(crate) fn resolve_url(base: Option<&str>, rel: &str) -> Option<String> {
    let r = strip_url(rel);
    let reference = split(&r);
    if let Some(scheme) = &reference.scheme {
        if !is_special(scheme) {
            return Some(format!("{scheme}{}", &r[scheme.len()..]));
        }
        let reference = split(&r.replace('\\', "/"));
        return serialize(Url {
            path: remove_dot_segments(&reference.path),
            ..reference
        });
    }
    let base = base.filter(|b| !b.is_empty())?;
    let b = split(&strip_url(base));
    if !b.scheme.as_deref().is_some_and(is_special) {
        return None;
    }
    let reference = split(&r.replace('\\', "/"));
    let t = if reference.authority.is_some() {
        Url {
            scheme: b.scheme,
            authority: reference.authority,
            path: remove_dot_segments(&reference.path),
            query: reference.query,
            fragment: reference.fragment,
        }
    } else if reference.path.is_empty() {
        Url {
            scheme: b.scheme,
            authority: b.authority,
            path: b.path,
            query: reference.query.or(b.query),
            fragment: reference.fragment,
        }
    } else if reference.path.starts_with('/') {
        Url {
            scheme: b.scheme,
            authority: b.authority,
            path: remove_dot_segments(&reference.path),
            query: reference.query,
            fragment: reference.fragment,
        }
    } else {
        let merged = merge(&b, &reference.path);
        Url {
            scheme: b.scheme,
            authority: b.authority,
            path: remove_dot_segments(&merged),
            query: reference.query,
            fragment: reference.fragment,
        }
    };
    serialize(t)
}

fn merge(base: &Url, ref_path: &str) -> String {
    if base.authority.is_some() && base.path.is_empty() {
        return format!("/{ref_path}");
    }
    let end = base.path.rfind('/').map_or(0, |i| i + 1);
    format!("{}{ref_path}", &base.path[..end])
}

/// RFC 3986 5.2.4; unlike `java.net.URI` it keeps empty segments
/// (`a//b`).
fn remove_dot_segments(path: &str) -> String {
    let mut input = path.to_string();
    let mut out = String::new();
    while !input.is_empty() {
        if input.starts_with("../") {
            input.drain(..3);
        } else if input.starts_with("./") || input.starts_with("/./") {
            input.drain(..2);
        } else if input == "/." {
            input = "/".into();
        } else if input.starts_with("/../") {
            input.drain(..3);
            pop_segment(&mut out);
        } else if input == "/.." {
            input = "/".into();
            pop_segment(&mut out);
        } else if input == "." || input == ".." {
            input.clear();
        } else {
            let from = usize::from(input.starts_with('/'));
            let next = input[from..].find('/').map_or(input.len(), |i| i + from);
            out.push_str(&input[..next]);
            input.drain(..next);
        }
    }
    out
}

fn pop_segment(out: &mut String) {
    let slash = out.rfind('/').unwrap_or(0);
    out.truncate(slash);
}

fn serialize(u: Url) -> Option<String> {
    let scheme = u.scheme.unwrap_or_default();
    let mut sb = format!("{scheme}:");
    let mut path = encode(&u.path, PATH_ENCODE);
    if let Some(authority) = &u.authority {
        sb.push_str("//");
        sb.push_str(&authority_of(&scheme, authority)?);
        if path.is_empty() {
            path = "/".into();
        }
    } else if scheme == "file" {
        sb.push_str("//");
    }
    if scheme == "file"
        && let Some(drive) = WINDOWS_DRIVE.captures(&path)
    {
        path = format!("/{}:{}", &drive[1], &path[3..]);
    }
    sb.push_str(&path);
    if let Some(q) = &u.query {
        sb.push('?');
        sb.push_str(&encode(q, QUERY_ENCODE));
    }
    if let Some(f) = &u.fragment {
        sb.push('#');
        sb.push_str(&encode(f, FRAGMENT_ENCODE));
    }
    Some(sb)
}

/// The authority, host lower-cased and a default port dropped; `None` for
/// an empty host (but `file`) or a bad port.
fn authority_of(scheme: &str, authority: &str) -> Option<String> {
    let (user_info, host_port) = match authority.rfind('@') {
        Some(at) => (&authority[..=at], &authority[at + 1..]),
        None => ("", authority),
    };
    let (host, port) = match host_port.rfind(':') {
        Some(colon) if !host_port[colon..].contains(']') => {
            (&host_port[..colon], Some(&host_port[colon + 1..]))
        }
        _ => (host_port, None),
    };
    if host.is_empty() && scheme != "file" {
        return None;
    }
    let mut sb = format!("{user_info}{}", lower(host));
    if let Some(port) = port
        && !port.is_empty()
    {
        if !port.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let p: u32 = if port.len() > 5 {
            99999
        } else {
            port.parse().ok()?
        };
        if p > 65535 {
            return None;
        }
        if !is_default_port(scheme, p) {
            sb.push(':');
            sb.push_str(&p.to_string());
        }
    }
    Some(sb)
}

fn is_special(scheme: &str) -> bool {
    matches!(scheme, "http" | "https" | "ftp" | "ws" | "wss" | "file")
}

/// WHATWG strips leading and trailing C0-or-space and every tab and
/// newline.
fn strip_url(s: &str) -> String {
    s.trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|&c| !matches!(c, '\t' | '\n' | '\r'))
        .collect()
}

// WHATWG percent-encode sets (beyond C0 controls and non-ASCII, always
// encoded)
const PATH_ENCODE: &str = " \"#<>?`{}";
const QUERY_ENCODE: &str = " \"#<>'";
const FRAGMENT_ENCODE: &str = " \"<>`";

fn encode(s: &str, set: &str) -> String {
    let mut sb = String::with_capacity(s.len());
    for c in s.chars() {
        if c > ' ' && c < '\u{7F}' && !set.contains(c) {
            sb.push(c);
            continue;
        }
        let mut buf = [0u8; 4];
        for b in c.encode_utf8(&mut buf).bytes() {
            sb.push_str(&format!("%{b:02X}"));
        }
    }
    sb
}

fn is_default_port(scheme: &str, port: u32) -> bool {
    match scheme {
        "http" | "ws" => port == 80,
        "https" | "wss" => port == 443,
        "ftp" => port == 21,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_js_whitespace() {
        assert_eq!("a", trim("\u{A0}\u{2003}a\u{FEFF}\u{3000}"));
        assert!(!is_ws('\u{85}'));
    }

    #[test]
    fn parses_ints_as_js() {
        assert_eq!(12.0, parse_int(" 12px"));
        assert_eq!(-3.0, parse_int("-3"));
        assert!(parse_int("x").is_nan());
    }
}
