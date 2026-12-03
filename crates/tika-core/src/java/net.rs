// SPDX-License-Identifier: Apache-2.0

//! The parts of `java.net.URI` Tika relies on: whether `new URI(s)`
//! accepts a string, and its scheme and path.
//!
//! Follows `java.net.URI.Parser` (RFC 2396 with Java's deviations): the
//! same character classes, `%` escapes, and "other" (non-ASCII, non-space,
//! non-control) characters where escapes are allowed. Authorities are
//! checked as registry-based names or bracketed IPv6 hosts, which is what
//! `new URI` accepts for any authority that is not a valid server form.
//!
//! `java.net.URL` is [`JavaUrl`] (in `super::url`).

pub use super::url::{JavaUrl, MalformedUrlError};

/// A parsed `java.net.URI`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaUri {
    pub scheme: Option<String>,
    /// `getPath()` (raw form): `None` for an opaque URI (`mailto:x`).
    pub path: Option<String>,
}

/// `java.net.URISyntaxException` (the reason is not kept).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UriSyntaxError;

impl std::fmt::Display for UriSyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("URISyntaxException")
    }
}

impl std::error::Error for UriSyntaxError {}

const ALPHA: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const DIGIT: &str = "0123456789";
const MARK: &str = "-_.!~*'()";
const RESERVED: &str = ";/?:@&=+$,[]";

/// A character class: allowed ASCII characters, plus whether `%XX` escapes
/// and "other" characters are allowed.
struct Class {
    ascii: String,
    escapes: bool,
}

fn class(parts: &[&str], escapes: bool) -> Class {
    Class {
        ascii: parts.concat(),
        escapes,
    }
}

fn unreserved() -> String {
    [ALPHA, DIGIT, MARK].concat()
}

fn uric() -> Class {
    class(&[RESERVED, &unreserved()], true)
}

fn path_class() -> Class {
    class(&[&unreserved(), ":@&=+$,", ";/"], true)
}

fn reg_name() -> Class {
    class(&[&unreserved(), "$,;:@&=+"], true)
}

/// Java's "other" category: non-ASCII, not a space char, not a control.
fn is_other(c: char) -> bool {
    (c as u32) >= 0x80 && !c.is_whitespace() && !c.is_control() && !is_space_char(c)
}

/// `Character.isSpaceChar`: Unicode space separators (Zs, Zl, Zp).
fn is_space_char(c: char) -> bool {
    matches!(
        c,
        '\u{20}' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// `checkChars`: every char of `s` is in `class`.
fn check(s: &[char], class: &Class) -> Result<(), UriSyntaxError> {
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c.is_ascii() && class.ascii.contains(c) {
            i += 1;
        } else if class.escapes && c == '%' {
            let hex = |j: usize| s.get(j).is_some_and(|c| c.is_ascii_hexdigit());
            if !(hex(i + 1) && hex(i + 2)) {
                return Err(UriSyntaxError);
            }
            i += 3;
        } else if class.escapes && is_other(c) {
            i += 1;
        } else {
            return Err(UriSyntaxError);
        }
    }
    Ok(())
}

/// First index in `s[from..to]` of a char in `stop`, else `to`.
fn scan(s: &[char], from: usize, to: usize, stop: &str) -> usize {
    (from..to).find(|&i| stop.contains(s[i])).unwrap_or(to)
}

fn check_authority(a: &[char]) -> Result<(), UriSyntaxError> {
    if check(a, &reg_name()).is_ok() {
        return Ok(());
    }
    // [userinfo@][IPv6]:port
    let s: String = a.iter().collect();
    let host_start = s.find('@').map_or(0, |i| i + 1);
    let host = &s[host_start..];
    let close = host.find(']').ok_or(UriSyntaxError)?;
    if !host.starts_with('[') {
        return Err(UriSyntaxError);
    }
    let v6 = &host[1..close];
    if v6.is_empty()
        || !v6
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.')
    {
        return Err(UriSyntaxError);
    }
    let port = &host[close + 1..];
    if !port.is_empty() && !(port.starts_with(':') && port[1..].chars().all(|c| c.is_ascii_digit()))
    {
        return Err(UriSyntaxError);
    }
    let user: Vec<char> = s[..host_start.saturating_sub(1)].chars().collect();
    check(&user, &class(&[&unreserved(), ";:&=+$,"], true))
}

impl JavaUri {
    /// `new URI(s)`; `Err` where Java throws `URISyntaxException`.
    pub fn parse(s: &str) -> Result<JavaUri, UriSyntaxError> {
        let c: Vec<char> = s.chars().collect();
        let n = c.len();
        let mut uri = JavaUri {
            scheme: None,
            path: None,
        };
        let colon = scan(&c, 0, n, "/?#:");
        let mut p;
        if colon < n && c[colon] == ':' {
            if colon == 0 || !c[0].is_ascii_alphabetic() {
                return Err(UriSyntaxError);
            }
            check(&c[1..colon], &class(&[ALPHA, DIGIT, "+-."], false))?;
            uri.scheme = Some(c[..colon].iter().collect());
            p = colon + 1;
            if p < n && c[p] == '/' {
                p = uri.hierarchical(&c, p)?;
            } else {
                let q = scan(&c, p, n, "#");
                if q <= p {
                    return Err(UriSyntaxError);
                }
                check(&c[p..q], &uric())?;
                p = q;
            }
        } else {
            p = uri.hierarchical(&c, 0)?;
        }
        if p < n && c[p] == '#' {
            check(&c[p + 1..], &uric())?;
            p = n;
        }
        if p < n {
            return Err(UriSyntaxError);
        }
        Ok(uri)
    }

    fn hierarchical(&mut self, c: &[char], start: usize) -> Result<usize, UriSyntaxError> {
        let n = c.len();
        let mut p = start;
        if c.get(p) == Some(&'/') && c.get(p + 1) == Some(&'/') {
            p += 2;
            let q = scan(c, p, n, "/?#");
            if q > p {
                check_authority(&c[p..q])?;
                p = q;
            } else if q >= n {
                // "//" alone: Java expects an authority
                return Err(UriSyntaxError);
            }
        }
        let q = scan(c, p, n, "?#");
        check(&c[p..q], &path_class())?;
        self.path = Some(c[p..q].iter().collect());
        p = q;
        if p < n && c[p] == '?' {
            p += 1;
            let q = scan(c, p, n, "#");
            check(&c[p..q], &uric())?;
            p = q;
        }
        Ok(p)
    }
}

/// `URLDecoder.decode(s, UTF_8)`: `+` is a space, `%XX` runs are decoded
/// as UTF-8 (the JDK's replacement rules). Panics with Java's
/// `IllegalArgumentException` message on a bad or incomplete escape.
pub fn url_decode(s: &str) -> String {
    let u: Vec<u16> = s.encode_utf16().collect();
    let n = u.len();
    let mut out: Vec<u16> = Vec::with_capacity(n);
    let pct = u16::from(b'%');
    let mut i = 0;
    while i < n {
        let c = u[i];
        if c == u16::from(b'+') {
            out.push(u16::from(b' '));
            i += 1;
        } else if c == pct {
            let mut bytes = Vec::new();
            let mut c = c;
            while i + 2 < n && c == pct {
                let v = parse_int_units(&u[i + 1..i + 3], 16).unwrap_or_else(|e| {
                    panic!("URLDecoder: Illegal hex characters in escape (%) pattern - {e}")
                });
                if v < 0 {
                    panic!(
                        "URLDecoder: Illegal hex characters in escape (%) pattern - negative value"
                    );
                }
                bytes.push(v as u8);
                i += 3;
                if i < n {
                    c = u[i];
                }
            }
            if i < n && c == pct {
                panic!("URLDecoder: Incomplete trailing escape (%) pattern");
            }
            out.extend(crate::java::lang::new_string_utf8(&bytes).encode_utf16());
        } else {
            out.push(c);
            i += 1;
        }
    }
    String::from_utf16_lossy(&out)
}

/// `Integer.parseInt(CharSequence, begin, end, radix)` over UTF-16 units;
/// `Err` is the `NumberFormatException` message.
fn parse_int_units(s: &[u16], radix: u32) -> Result<i32, String> {
    let error = |i: usize| format!("Error at index {i} in: \"{}\"", String::from_utf16_lossy(s));
    let mut i = 0;
    let mut negative = false;
    if s.is_empty() {
        return Err(error(0));
    }
    if s[0] < u16::from(b'0') {
        if s[0] == u16::from(b'-') {
            negative = true;
        } else if s[0] != u16::from(b'+') {
            return Err(error(0));
        }
        i += 1;
        if i == s.len() {
            return Err(error(i));
        }
    }
    let mut result: i64 = 0;
    while i < s.len() {
        let d = crate::java::lang::digit(u32::from(s[i]), radix).ok_or_else(|| error(i))?;
        result = result * i64::from(radix) + i64::from(d);
        if result > i64::from(i32::MAX) + 1 {
            return Err(error(i));
        }
        i += 1;
    }
    let v = if negative { -result } else { result };
    i32::try_from(v).map_err(|_| error(s.len() - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(s: &str) -> Option<String> {
        JavaUri::parse(s).unwrap().path
    }

    #[test]
    fn accepts_what_java_accepts() {
        assert_eq!(Some("test.html".into()), path("test.html"));
        assert_eq!(
            Some("/2002/07/owl".into()),
            path("http://www.w3.org/2002/07/owl#")
        );
        assert_eq!(Some("/a/b.txt".into()), path("ftp://u@host:21/a/b.txt?q=1"));
        assert_eq!(Some("/x".into()), path("http://[::1]:8080/x"));
        assert_eq!(Some("документ.txt".into()), path("документ.txt"));
        assert_eq!(Some("a%20b".into()), path("a%20b"));
        let mailto = JavaUri::parse("mailto:x@y").unwrap();
        assert_eq!((Some("mailto".into()), None), (mailto.scheme, mailto.path));
    }

    #[test]
    fn rejects_what_java_rejects() {
        for s in [
            "a b",
            "a%zz",
            r"C:\x.txt",
            "x:",
            "1x:y",
            "//",
            "a<b",
            "a\"b",
            "a#b#c",
        ] {
            assert_eq!(Err(UriSyntaxError), JavaUri::parse(s), "{s}");
        }
    }

    /// `URLDecoder.decode(s, "UTF-8")` on JDK 21 (generated in Docker).
    const URL_DECODE: &[(&str, Result<&str, &str>)] = &[
        ("text%2Etxt", Ok("text.txt")),
        ("a+b", Ok("a b")),
        ("%C3%A9", Ok("\u{e9}")),
        ("%e9", Ok("\u{fffd}")),
        ("%e9x", Ok("\u{fffd}x")),
        (
            "%zz",
            Err(
                "URLDecoder: Illegal hex characters in escape (%) pattern - Error at index 0 in: \"zz\"",
            ),
        ),
        (
            "%-1",
            Err("URLDecoder: Illegal hex characters in escape (%) pattern - negative value"),
        ),
        ("%+41", Ok("\u{4}1")),
        (
            "a%4",
            Err("URLDecoder: Incomplete trailing escape (%) pattern"),
        ),
        (
            "%",
            Err("URLDecoder: Incomplete trailing escape (%) pattern"),
        ),
        (
            "%41%zz",
            Err(
                "URLDecoder: Illegal hex characters in escape (%) pattern - Error at index 0 in: \"zz\"",
            ),
        ),
        (
            "x%",
            Err("URLDecoder: Incomplete trailing escape (%) pattern"),
        ),
        (
            "%%41",
            Err(
                "URLDecoder: Illegal hex characters in escape (%) pattern - Error at index 0 in: \"%4\"",
            ),
        ),
        (
            "%4",
            Err("URLDecoder: Incomplete trailing escape (%) pattern"),
        ),
        ("%ED%A0%80", Ok("\u{fffd}")),
        ("%F0%9F%98%80", Ok("\u{1f600}")),
        ("%41+%42", Ok("A B")),
        (
            "%41%4",
            Err("URLDecoder: Incomplete trailing escape (%) pattern"),
        ),
        ("%-0", Ok("\u{0}")),
        (
            "%0g",
            Err(
                "URLDecoder: Illegal hex characters in escape (%) pattern - Error at index 1 in: \"0g\"",
            ),
        ),
        (
            "%+-1",
            Err(
                "URLDecoder: Illegal hex characters in escape (%) pattern - Error at index 1 in: \"+-\"",
            ),
        ),
        (
            "%\u{e9}1",
            Err(
                "URLDecoder: Illegal hex characters in escape (%) pattern - Error at index 0 in: \"\u{e9}1\"",
            ),
        ),
    ];

    #[test]
    fn url_decode_matches_java() {
        for &(input, expected) in URL_DECODE {
            let ours = std::panic::catch_unwind(|| url_decode(input)).map_err(|e| {
                e.downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default()
            });
            assert_eq!(
                expected.map(String::from).map_err(String::from),
                ours,
                "{input:?}"
            );
        }
    }
}
