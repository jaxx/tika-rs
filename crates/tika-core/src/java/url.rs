// SPDX-License-Identifier: Apache-2.0

//! `java.net.URL` as Tika uses it: `new URL(spec)`, `new URL(context,
//! spec)`, `new URL(protocol, host, port, file)`, the getters and
//! `toExternalForm()`.
//!
//! Follows the JDK's `URL` constructor and `URLStreamHandler.parseURL`
//! (no RFC 3986 normalisation, the JDK's own `..` removal). The protocols
//! are the JDK's built-in ones; `jar` is parsed as a hierarchical URL (the
//! JDK's jar handler checks for `!/`), `mailto` as the JDK's mailto handler.

use std::fmt;

/// The JDK's built-in protocol handlers.
const PROTOCOLS: [&str; 8] = [
    "file", "ftp", "http", "https", "jar", "jmod", "jrt", "mailto",
];

/// A parsed `java.net.URL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaUrl {
    protocol: String,
    host: String,
    port: i32,
    authority: Option<String>,
    user_info: Option<String>,
    path: String,
    query: Option<String>,
    ref_: Option<String>,
}

/// `java.net.MalformedURLException`, with its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MalformedUrlError(pub String);

impl fmt::Display for MalformedUrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MalformedUrlError {}

fn malformed(message: impl Into<String>) -> MalformedUrlError {
    MalformedUrlError(message.into())
}

/// `URL.isValidProtocol`.
fn is_valid_protocol(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(char::is_alphabetic)
        && chars.all(|c| c.is_alphanumeric() || matches!(c, '.' | '+' | '-'))
}

/// `URL.toLowerCase`: `jrt`, `file` and `jar` as given, else lower case.
fn lower_protocol(s: &str) -> String {
    if matches!(s, "jrt" | "file" | "jar") {
        s.to_string()
    } else {
        s.to_lowercase()
    }
}

/// `Integer.parseInt(s, 10)` for a port.
fn parse_port(s: &str) -> Result<i32, MalformedUrlError> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Err(malformed(format!("For input string: \"{s}\"")));
    }
    s.parse::<i32>()
        .map_err(|_| malformed(format!("For input string: \"{s}\"")))
}

/// `String.lastIndexOf(ch, from)`.
fn last_index_of(s: &str, ch: char, from: isize) -> Option<usize> {
    if from < 0 {
        return None;
    }
    let end = (from as usize + 1).min(s.len());
    s[..end].rfind(ch)
}

impl JavaUrl {
    /// `new URL(spec)`.
    pub fn parse(spec: &str) -> Result<JavaUrl, MalformedUrlError> {
        Self::parse_with_context(None, spec)
    }

    /// `new URL(context, spec)`.
    pub fn parse_with_context(
        context: Option<&JavaUrl>,
        spec: &str,
    ) -> Result<JavaUrl, MalformedUrlError> {
        let original = spec;
        let bytes = spec.as_bytes();
        let mut limit = spec.len();
        // whitespace and controls at either end
        while limit > 0 && bytes[limit - 1] <= b' ' {
            limit -= 1;
        }
        let mut start = 0;
        while start < limit && bytes[start] <= b' ' {
            start += 1;
        }
        if spec.len() >= start + 4
            && spec.as_bytes()[start..start + 4].eq_ignore_ascii_case(b"url:")
        {
            start += 4;
        }
        // a ref relative to the context: protocols cannot start with '#'
        let a_ref = start < spec.len() && bytes[start] == b'#';
        let mut new_protocol = None;
        if !a_ref {
            let mut i = start;
            while i < limit && bytes[i] != b'/' {
                if bytes[i] == b':' {
                    let s = lower_protocol(&spec[start..i]);
                    if is_valid_protocol(&s) {
                        new_protocol = Some(s);
                        start = i + 1;
                    }
                    break;
                }
                i += 1;
            }
        }
        let mut url = JavaUrl {
            protocol: String::new(),
            host: String::new(),
            port: -1,
            authority: None,
            user_info: None,
            path: String::new(),
            query: None,
            ref_: None,
        };
        let mut protocol = new_protocol.clone();
        let mut path: Option<String> = None;
        let mut is_relative = false;
        if let Some(c) = context
            && new_protocol
                .as_deref()
                .is_none_or(|p| p.eq_ignore_ascii_case(&c.protocol))
        {
            // a hierarchical context keeps its protocol even when the spec
            // names it (RFC 2396 5.2.3)
            if c.path.starts_with('/') {
                new_protocol = None;
            }
            if new_protocol.is_none() {
                protocol = Some(c.protocol.clone());
                url.authority = c.authority.clone();
                url.user_info = c.user_info.clone();
                url.host = c.host.clone();
                url.port = c.port;
                path = Some(c.path.clone());
                is_relative = true;
            }
        }
        let Some(protocol) = protocol else {
            return Err(malformed(format!("no protocol: {original}")));
        };
        if !PROTOCOLS.contains(&protocol.as_str()) {
            return Err(malformed(format!("unknown protocol: {protocol}")));
        }
        url.protocol = protocol;
        if let Some(i) = spec[start..].find('#').map(|i| i + start) {
            url.ref_ = Some(spec[i + 1..limit.max(i + 1)].to_string());
            limit = i;
        }
        // query and fragment inherited (RFC 2396 5.2.2)
        if is_relative && start == limit {
            url.query = context.and_then(|c| c.query.clone());
            if url.ref_.is_none() {
                url.ref_ = context.and_then(|c| c.ref_.clone());
            }
        }
        if url.protocol == "mailto" {
            url.parse_mailto(spec, start, limit)?;
        } else {
            url.parse_url(spec, start, limit, path)?;
        }
        Ok(url)
    }

    /// `sun.net.www.protocol.mailto.Handler.parseURL`.
    fn parse_mailto(
        &mut self,
        spec: &str,
        start: usize,
        limit: usize,
    ) -> Result<(), MalformedUrlError> {
        let file = if start < limit {
            &spec[start..limit]
        } else {
            ""
        };
        if file.chars().all(|c| c == ' ') {
            return Err(malformed("No email address"));
        }
        // setURL(u, protocol, "", port, file, null)
        self.host = String::new();
        self.authority = None;
        self.user_info = None;
        self.ref_ = None;
        match file.rfind('?') {
            Some(q) => {
                self.query = Some(file[q + 1..].to_string());
                self.path = file[..q].to_string();
            }
            None => {
                self.query = None;
                self.path = file.to_string();
            }
        }
        Ok(())
    }

    /// `URLStreamHandler.parseURL(u, spec, start, limit)`.
    fn parse_url(
        &mut self,
        spec: &str,
        mut start: usize,
        mut limit: usize,
        mut path: Option<String>,
    ) -> Result<(), MalformedUrlError> {
        let mut spec = spec;
        let mut query_only = false;
        if start < limit {
            // Java looks for '?' from the spec's start
            let query_start = spec.find('?');
            query_only = query_start == Some(start);
            if let Some(q) = query_start
                && q < limit
            {
                self.query = Some(spec[q + 1..limit].to_string());
                limit = limit.min(q);
                spec = &spec[..q];
            }
        }
        let bytes = spec.as_bytes();
        let is_unc = start + 4 <= limit && bytes[start..start + 4] == *b"////";
        if !is_unc && start + 2 <= limit && bytes[start] == b'/' && bytes[start + 1] == b'/' {
            start += 2;
            let mut i = spec[start..].find('/').map_or(usize::MAX, |i| i + start);
            if i > limit {
                i = spec[start..].find('?').map_or(usize::MAX, |i| i + start);
                if i > limit {
                    i = limit;
                }
            }
            let authority = spec[start..i].to_string();
            let mut host = Some(authority.clone());
            match authority.find('@') {
                Some(at) if Some(at) != authority.rfind('@') => {
                    // more than one '@': not server based
                    self.user_info = None;
                    host = None;
                }
                Some(at) => {
                    let user_info = &authority[..at];
                    if user_info
                        .chars()
                        .any(|c| c < ' ' || matches!(c, '\u{7F}' | '\\' | ']'))
                    {
                        return Err(malformed("Illegal character found in user-info"));
                    }
                    self.user_info = Some(user_info.to_string());
                    host = Some(authority[at + 1..].to_string());
                }
                None => self.user_info = None,
            }
            match host {
                Some(h) => {
                    let (h, port) = split_host_port(&h, &authority)?;
                    self.host = h;
                    self.port = port;
                }
                None => self.host = String::new(),
            }
            if self.port < -1 {
                return Err(malformed(format!("Invalid port number :{}", self.port)));
            }
            start = i;
            // a defined authority: the path is the spec's only (RFC 2396
            // 5.2.4)
            if !authority.is_empty() {
                path = Some(String::new());
            }
            self.authority = Some(authority);
        }
        let mut is_rel_path = false;
        if start < limit {
            if bytes[start] == b'/' {
                path = Some(spec[start..limit].to_string());
            } else if let Some(p) = path.as_deref().filter(|p| !p.is_empty()) {
                is_rel_path = true;
                let ind = p.rfind('/');
                let separator = if ind.is_none() && self.authority.is_some() {
                    "/"
                } else {
                    ""
                };
                let keep = ind.map_or(0, |i| i + 1);
                path = Some(format!("{}{separator}{}", &p[..keep], &spec[start..limit]));
            } else {
                let separator = if self.authority.is_some() { "/" } else { "" };
                path = Some(format!("{separator}{}", &spec[start..limit]));
            }
        } else if query_only && let Some(p) = path.as_deref() {
            let ind = p.rfind('/').unwrap_or(0);
            path = Some(format!("{}/", &p[..ind]));
        }
        let mut path = path.unwrap_or_default();
        if is_rel_path {
            remove_dots(&mut path);
        }
        self.path = path;
        Ok(())
    }

    /// `getProtocol()`.
    pub fn get_protocol(&self) -> &str {
        &self.protocol
    }

    /// `getHost()`.
    pub fn get_host(&self) -> &str {
        &self.host
    }

    /// `getPort()`: -1 when not given.
    pub fn get_port(&self) -> i32 {
        self.port
    }

    /// `getPath()`.
    pub fn get_path(&self) -> &str {
        &self.path
    }

    /// `getQuery()`.
    pub fn get_query(&self) -> Option<&str> {
        self.query.as_deref()
    }

    /// `getRef()`.
    pub fn get_ref(&self) -> Option<&str> {
        self.ref_.as_deref()
    }

    /// `getAuthority()`.
    pub fn get_authority(&self) -> Option<&str> {
        self.authority.as_deref()
    }

    /// `new URL(protocol, host, port, file)`.
    pub fn from_parts(
        protocol: &str,
        host: &str,
        port: i32,
        file: &str,
    ) -> Result<JavaUrl, MalformedUrlError> {
        let protocol = lower_protocol(protocol);
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host.to_string()
        };
        if port < -1 {
            return Err(malformed(format!("Invalid port number :{port}")));
        }
        let authority = if port == -1 {
            host.clone()
        } else {
            format!("{host}:{port}")
        };
        let (file, ref_) = match file.find('#') {
            Some(i) => (&file[..i], Some(file[i + 1..].to_string())),
            None => (file, None),
        };
        let (path, query) = match file.rfind('?') {
            Some(q) => (file[..q].to_string(), Some(file[q + 1..].to_string())),
            None => (file.to_string(), None),
        };
        if !PROTOCOLS.contains(&protocol.as_str()) {
            return Err(malformed(format!("unknown protocol: {protocol}")));
        }
        Ok(JavaUrl {
            protocol,
            host,
            port,
            authority: Some(authority),
            user_info: None,
            path,
            query,
            ref_,
        })
    }

    /// `toExternalForm()` (and `toString()`).
    pub fn to_external_form(&self) -> String {
        let mut s = format!("{}:", self.protocol);
        if let Some(a) = self.authority.as_deref().filter(|a| !a.is_empty()) {
            s.push_str("//");
            s.push_str(a);
        }
        s.push_str(&self.path);
        if let Some(q) = &self.query {
            s.push('?');
            s.push_str(q);
        }
        if let Some(r) = &self.ref_ {
            s.push('#');
            s.push_str(r);
        }
        s
    }
}

impl fmt::Display for JavaUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_external_form())
    }
}

/// The host and port of an authority's host part (`parseURL`).
fn split_host_port(host: &str, authority: &str) -> Result<(String, i32), MalformedUrlError> {
    if host.starts_with('[') {
        let Some(ind) = host.find(']').filter(|&i| i > 2) else {
            return Err(malformed(format!("Invalid authority field: {authority}")));
        };
        let literal = &host[1..ind];
        if !is_ipv6_literal(literal) {
            return Err(malformed(format!("Invalid host: {}", &host[..=ind])));
        }
        let mut port = -1;
        if host.len() > ind + 1 {
            if host.as_bytes()[ind + 1] != b':' {
                return Err(malformed(format!("Invalid authority field: {authority}")));
            }
            if host.len() > ind + 2 {
                port = parse_port(&host[ind + 2..])?;
            }
        }
        return Ok((host[..=ind].to_string(), port));
    }
    let (name, port) = match host.find(':') {
        Some(ind) => {
            let port = if host.len() > ind + 1 {
                parse_port(&host[ind + 1..])?
            } else {
                -1
            };
            (&host[..ind], port)
        }
        None => (host, -1),
    };
    if let Some(c) = name.chars().find(|&c| !is_host_char(c)) {
        return Err(malformed(format!("Illegal character found in host: {c:?}")));
    }
    Ok((name.to_string(), port))
}

/// `IPAddressUtil.checkHostString`: what a host name may hold (JDK 21
/// refuses controls, space, `"<>\]^`{|}`, DEL and characters whose
/// compatibility form holds a delimiter).
fn is_host_char(c: char) -> bool {
    const OTHERS: [u32; 17] = [
        8263, 8264, 8265, 8448, 8449, 8453, 8454, 10868, 65109, 65110, 65119, 65131, 65283, 65295,
        65306, 65311, 65312,
    ];
    !(c <= ' '
        || matches!(
            c,
            '"' | '<' | '>' | '\\' | ']' | '^' | '`' | '{' | '|' | '}' | '\u{7F}'
        )
        || OTHERS.contains(&(c as u32)))
}

/// `IPAddressUtil.isIPv6LiteralAddress` (with an optional `%scope`).
fn is_ipv6_literal(s: &str) -> bool {
    let addr = s.split('%').next().unwrap_or("");
    addr.parse::<std::net::Ipv6Addr>().is_ok()
}

/// `parseURL`'s removal of `/./`, `/../`, a trailing `/..`, a leading `./`
/// and a trailing `/.` from a relative path.
fn remove_dots(path: &mut String) {
    while let Some(i) = path.find("/./") {
        path.replace_range(i..i + 2, "");
    }
    let mut i = 0;
    while let Some(found) = path[i..].find("/../").map(|f| f + i) {
        // a "/../" cancels the segment before it, unless that is "/../"
        match last_index_of(path, '/', found as isize - 1) {
            // Java compares the absolute index with 0
            Some(limit)
                if found > 0 && path[limit..].find("/../").map(|x| x + limit) != Some(0) =>
            {
                path.replace_range(limit..found + 3, "");
                i = 0;
            }
            _ => i = found + 3,
        }
    }
    while path.ends_with("/..") {
        // Java takes the first "/.." here
        let i = path.find("/..").unwrap_or(0);
        match last_index_of(path, '/', i as isize - 1) {
            Some(limit) => path.truncate(limit + 1),
            None => break,
        }
    }
    if path.starts_with("./") && path.len() > 2 {
        path.replace_range(..2, "");
    }
    if path.ends_with("/.") {
        path.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(base: &str, spec: &str) -> String {
        let base = JavaUrl::parse(base).unwrap();
        JavaUrl::parse_with_context(Some(&base), spec)
            .unwrap()
            .to_external_form()
    }

    #[test]
    fn absolute() {
        let u = JavaUrl::parse("HTTP://user@Example.com:8080/a/b?q=1#f").unwrap();
        assert_eq!("http", u.get_protocol());
        assert_eq!("Example.com", u.get_host());
        assert_eq!(8080, u.get_port());
        assert_eq!("/a/b", u.get_path());
        assert_eq!(Some("q=1"), u.get_query());
        assert_eq!(Some("f"), u.get_ref());
        assert_eq!(
            "http://user@Example.com:8080/a/b?q=1#f",
            u.to_external_form()
        );
    }

    #[test]
    fn rejects() {
        assert!(JavaUrl::parse("foo").is_err());
        assert!(JavaUrl::parse("foo:bar").is_err());
        assert!(JavaUrl::parse("http://h:x/").is_err());
        assert!(JavaUrl::parse("mailto:").is_err());
    }

    #[test]
    fn relative() {
        let b = "http://a/b/c/d;p?q";
        assert_eq!("http://a/b/c/g", resolve(b, "g"));
        assert_eq!("http://a/b/c/g/", resolve(b, "g/"));
        assert_eq!("http://a/g", resolve(b, "/g"));
        assert_eq!("http://g", resolve(b, "//g"));
        assert_eq!("http://a/b/c/?y", resolve(b, "?y"));
        assert_eq!("http://a/b/c/d;p?q#s", resolve(b, "#s"));
        assert_eq!("http://a/b/c/", resolve(b, "."));
        assert_eq!("http://a/b/", resolve(b, ".."));
        assert_eq!("http://a/b/g", resolve(b, "../g"));
        assert_eq!("http://a/", resolve(b, "../.."));
        assert_eq!("http://a/../g", resolve(b, "../../../g"));
        assert_eq!("http://a/b/c/g", resolve(b, "http:g"));
        assert_eq!("https://x/y", resolve(b, "https://x/y"));
        assert_eq!("http://a/b/c/d;p?q", resolve(b, ""));
        assert_eq!("file:/tmp/x.html", resolve("file:/tmp/a.html", "x.html"));
    }
}
