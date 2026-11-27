// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.FilenameUtils`, with the part of commons-io's
//! `getPrefixLength` it relies on.

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::java::{java_is_blank, java_len, java_trim};
use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::mime::MimeTypes;

/// Characters escaped by [`normalize`]: C0 controls and `? : * < > | " '`.
pub const RESERVED_FILENAME_CHARACTERS: [char; 40] = [
    '\u{00}', '\u{01}', '\u{02}', '\u{03}', '\u{04}', '\u{05}', '\u{06}', '\u{07}', '\u{08}',
    '\u{09}', '\u{0A}', '\u{0B}', '\u{0C}', '\u{0D}', '\u{0E}', '\u{0F}', '\u{10}', '\u{11}',
    '\u{12}', '\u{13}', '\u{14}', '\u{15}', '\u{16}', '\u{17}', '\u{18}', '\u{19}', '\u{1A}',
    '\u{1B}', '\u{1C}', '\u{1D}', '\u{1E}', '\u{1F}', '?', ':', '*', '<', '>', '|', '"', '\'',
];

// Java: \A\.(?i)[a-z0-9]{1,5}\Z — (?i) without UNICODE_CASE is ASCII-only,
// and \Z also matches before a final line terminator.
static ASCII_NUMERIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A\.[a-zA-Z0-9]{1,5}(?:\r\n|[\n\r\x{85}\x{2028}\x{2029}])?\z")
        .expect("valid regex")
});

/// Escape reserved characters as `%XX` (upper-case hex).
pub fn normalize(name: &str) -> String {
    let mut sb = String::with_capacity(name.len());
    for c in name.chars() {
        if RESERVED_FILENAME_CHARACTERS.contains(&c) {
            sb.push_str(&format!("%{:02X}", c as u32));
        } else {
            sb.push(c);
        }
    }
    sb
}

/// The last path segment after any of `/`, `\` or `:` (old Mac paths,
/// `C:name`); `""` for `.` and `..`.
pub fn get_name(path: &str) -> &str {
    if path.is_empty() {
        return "";
    }
    let cut = path.rfind(['/', '\\', ':']).map_or(0, |i| i + 1);
    let cand = &path[cut..];
    if cand == ".." || cand == "." {
        return "";
    }
    cand
}

/// The extension of the last segment, dot included, if it is 1-5 ASCII
/// letters/digits; else `""`.
pub fn get_suffix_from_path(path: &str) -> &str {
    let n = get_name(path);
    if let Some(i) = n.rfind('.') {
        // Java compares UTF-16 lengths; byte lengths differ only for
        // non-ASCII suffixes, which the pattern rejects anyway.
        if n.len() - i < 6 {
            let suffix = &n[i..];
            if ASCII_NUMERIC.is_match(suffix) {
                return suffix;
            }
        }
    }
    ""
}

/// Java `Path.normalize()`: drop `.`, fold `name/..`, drop `..` right after
/// a root, keep leading `..` of a relative path.
fn lexical_normalize(p: &Path) -> PathBuf {
    let mut out: Vec<Component<'_>> = Vec::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.last() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir) | Some(Component::Prefix(_)) => {}
                _ => out.push(c),
            },
            _ => out.push(c),
        }
    }
    out.iter().collect()
}

/// Resolve `name` against `dir`, failing if the result (lexically, then
/// after following symlinks when both exist) leaves `dir`.
pub fn resolve_within(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let normalized_dir = lexical_normalize(dir);
    let resolved = lexical_normalize(&normalized_dir.join(name));
    if !resolved.starts_with(&normalized_dir) {
        return Err(io::Error::other(format!(
            "'{name}' resolves to '{}', which is outside of '{}'",
            resolved.display(),
            normalized_dir.display()
        )));
    }
    // defense in depth against symlink traversal (only if the paths exist)
    if resolved.exists() && normalized_dir.exists() {
        let real_dir = normalized_dir.canonicalize()?;
        let real_resolved = resolved.canonicalize()?;
        if !real_resolved.starts_with(&real_dir) {
            return Err(io::Error::other(format!(
                "'{name}' resolves to '{}', which is outside of '{}'",
                real_resolved.display(),
                real_dir.display()
            )));
        }
    }
    Ok(resolved)
}

// ---------- the MIME-aware part ----------

/// Java `String.isBlank` on a nullable string (`StringUtils.isBlank`).
fn is_blank(s: Option<&str>) -> bool {
    s.is_none_or(java_is_blank)
}

/// Java `s.substring(begin)` with `begin` in UTF-16 units; an index past
/// the end is Java's `StringIndexOutOfBoundsException`.
fn substring_from(s: &str, begin: usize) -> &str {
    let len = java_len(s);
    if begin > len {
        panic!("Range [{begin}, {len}) out of bounds for length {len}");
    }
    &s[utf16_byte_index(s, begin)..]
}

/// The byte index of UTF-16 unit `units` (rounded down to a char
/// boundary; Java would split a surrogate pair there).
fn utf16_byte_index(s: &str, units: usize) -> usize {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        if n + c.len_utf16() > units {
            return i;
        }
        n += c.len_utf16();
    }
    s.len()
}

/// Java `s.substring(0, end)` with `end` in UTF-16 units.
fn substring_to(s: &str, end: i64) -> &str {
    let len = java_len(s);
    if end < 0 || end as usize > len {
        panic!("Range [0, {end}) out of bounds for length {len}");
    }
    &s[..utf16_byte_index(s, end as usize)]
}

fn is_separator(c: u16) -> bool {
    c == u16::from(b'/') || c == u16::from(b'\\')
}

/// commons-io `FilenameUtils.getPrefixLength` (2.22.0) on a system
/// without drive letters (Linux, as the Java goldens run): `-1` where it
/// returns `NOT_FOUND`; may exceed the length for `~user` without a
/// separator.
fn commons_prefix_length(file_name: &str) -> i64 {
    let s: Vec<u16> = file_name.encode_utf16().collect();
    let len = s.len();
    if len == 0 {
        return 0;
    }
    let ch0 = s[0];
    let tilde = u16::from(b'~');
    if ch0 == u16::from(b':') {
        return -1;
    }
    if len == 1 {
        if ch0 == tilde {
            // a length greater than the input
            return 2;
        }
        return i64::from(is_separator(ch0));
    }
    let index_of = |c: u8, from: usize| {
        s[from..]
            .iter()
            .position(|&u| u == u16::from(c))
            .map(|p| p + from)
    };
    if ch0 == tilde {
        let pos_unix = index_of(b'/', 1);
        let pos_win = index_of(b'\\', 1);
        return match (pos_unix, pos_win) {
            (None, None) => len as i64 + 1,
            (Some(a), Some(b)) => a.min(b) as i64 + 1,
            (Some(a), None) | (None, Some(a)) => a as i64 + 1,
        };
    }
    let ch1 = s[1];
    if ch1 == u16::from(b':') {
        let upper = if (u16::from(b'a')..=u16::from(b'z')).contains(&ch0) {
            ch0 - 32
        } else {
            ch0
        };
        if (u16::from(b'A')..=u16::from(b'Z')).contains(&upper) {
            if len == 2 {
                // !FileSystem.getCurrent().supportsDriveLetter()
                return 0;
            }
            return if is_separator(s[2]) { 3 } else { 2 };
        }
        if ch0 == u16::from(b'/') {
            return 1;
        }
        return -1;
    }
    if !is_separator(ch0) || !is_separator(ch1) {
        return i64::from(is_separator(ch0));
    }
    let pos_unix = index_of(b'/', 2);
    let pos_win = index_of(b'\\', 2);
    if (pos_unix.is_none() && pos_win.is_none()) || pos_unix == Some(2) || pos_win == Some(2) {
        return -1;
    }
    let pos = match (pos_unix, pos_win) {
        (Some(a), Some(b)) => a.min(b),
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => unreachable!(),
    } + 1;
    let host = String::from_utf16_lossy(&s[2..pos - 1]);
    if is_ipv6_address(&host) || is_rfc3986_host_name(&host) {
        pos as i64
    } else {
        -1
    }
}

/// Java `s.split(regex)` for a one-char literal: trailing empty strings
/// removed.
fn java_split(s: &str, sep: char) -> Vec<&str> {
    let mut parts: Vec<&str> = s.split(sep).collect();
    while parts.last() == Some(&"") {
        parts.pop();
    }
    parts
}

fn is_ipv4_address(name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    parts.len() == 4
        && parts.iter().all(|p| {
            (1..=3).contains(&p.len())
                && p.bytes().all(|b| b.is_ascii_digit())
                && p.parse::<u32>().is_ok_and(|v| v <= 255)
                && !(p.len() > 1 && p.starts_with('0'))
        })
}

fn is_ipv6_address(address: &str) -> bool {
    let compressed = address.contains("::");
    if compressed && address.find("::") != address.rfind("::") {
        return false;
    }
    if (address.starts_with(':') && !address.starts_with("::"))
        || (address.ends_with(':') && !address.ends_with("::"))
    {
        return false;
    }
    let mut octets = java_split(address, ':');
    if compressed {
        if address.ends_with("::") {
            octets.push("");
        } else if address.starts_with("::") && !octets.is_empty() {
            octets.remove(0);
        }
    }
    if octets.len() > 8 {
        return false;
    }
    let mut valid = 0;
    let mut empty = 0;
    for (i, octet) in octets.iter().enumerate() {
        if octet.is_empty() {
            empty += 1;
            if empty > 1 {
                return false;
            }
        } else {
            empty = 0;
            if i == octets.len() - 1 && octet.contains('.') {
                if !is_ipv4_address(octet) {
                    return false;
                }
                valid += 2;
                continue;
            }
            if java_len(octet) > 4 {
                return false;
            }
            // Integer.parseInt(octet, 16): an optional sign, then digits
            match crate::java::lang::parse_int(octet, 16) {
                Ok(v) if (0..=0xFFFF).contains(&v) => {}
                _ => return false,
            }
        }
        valid += 1;
    }
    valid <= 8 && (valid >= 8 || compressed)
}

fn is_rfc3986_host_name(name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            // a trailing period is legal; otherwise a ".." sequence
            return i == parts.len() - 1;
        }
        let mut bytes = part.chars();
        if java_len(part) > 63
            || !bytes.next().is_some_and(|c| c.is_ascii_alphanumeric())
            || !bytes.all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return false;
        }
    }
    true
}

/// Tika's `getPrefixLength`: commons-io's, plus a bare upper-case drive
/// (`C:`).
fn get_prefix_length(path: &str) -> i64 {
    let prefix = commons_prefix_length(path);
    if prefix > 0 {
        return prefix;
    }
    let b = path.as_bytes();
    if path.len() == 2 && b[0].is_ascii_uppercase() && b[1] == b':' {
        return 2;
    }
    0
}

fn strip_prefix(path: &str) -> &str {
    let prefix = get_prefix_length(path);
    if prefix > 0 {
        substring_from(path, prefix as usize)
    } else {
        path
    }
}

static PROTOCOL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("[A-Za-z0-9]{1,10}://+").expect("valid regex"));
static LEADING_DOTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A\.+").expect("valid regex"));
static DOT_PAIRS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\.\.)+").expect("valid regex"));
static DOT_RUNS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.{2,}").expect("valid regex"));
static SLASHES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[/\\]+").expect("valid regex"));
static COLONS: LazyLock<Regex> = LazyLock::new(|| Regex::new(":+").expect("valid regex"));
static COLONS_BACKSLASHES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[:\\]+").expect("valid regex"));
static FORWARD_SLASHES: LazyLock<Regex> = LazyLock::new(|| Regex::new("/+").expect("valid regex"));

/// The text after the last protocol (`https://`) match, if any.
fn remove_protocol(path: &str) -> &str {
    match PROTOCOL.find_iter(path).last() {
        Some(m) => &path[m.end()..],
        None => path,
    }
}

/// Java `replaceAll("/+\\Z", "")`: `\Z` also matches before a final line
/// terminator.
fn strip_trailing_slashes(path: &str) -> String {
    let terminator = ["\r\n", "\n", "\r", "\u{85}", "\u{2028}", "\u{2029}"]
        .into_iter()
        .find(|t| path.ends_with(t))
        .unwrap_or("");
    let body = &path[..path.len() - terminator.len()];
    format!("{}{terminator}", body.trim_end_matches('/'))
}

fn get_embedded_name(metadata: &Metadata) -> Option<&str> {
    [
        &*tika_core_properties::RESOURCE_NAME_KEY,
        &*tika_core_properties::INTERNAL_PATH,
        &*tika_core_properties::EMBEDDED_RELATIONSHIP_ID,
        &*tika_core_properties::EMBEDDED_RESOURCE_PATH,
    ]
    .into_iter()
    .map(|p| metadata.get(p))
    .find(|v| !is_blank(*v))
    .unwrap_or_else(|| metadata.get(&*tika_core_properties::ORIGINAL_RESOURCE_NAME))
}

fn get_embedded_path(metadata: &Metadata) -> Option<&str> {
    [
        &*tika_core_properties::EMBEDDED_RESOURCE_PATH,
        &*tika_core_properties::INTERNAL_PATH,
        &*tika_core_properties::RESOURCE_NAME_KEY,
        &*tika_core_properties::EMBEDDED_RELATIONSHIP_ID,
    ]
    .into_iter()
    .map(|p| metadata.get(p))
    .find(|v| !is_blank(*v))
    .unwrap_or_else(|| metadata.get(&*tika_core_properties::ORIGINAL_RESOURCE_NAME))
}

/// `namePart` cut to fit `max_length` UTF-16 units with `...` and the
/// extension.
fn shortened(name_part: &str, extension: &str, max_length: usize) -> String {
    let keep = max_length as i64 - java_len(extension) as i64 - 3;
    format!("{}...{extension}", substring_to(name_part, keep))
}

/// A safe file name (no directories) for an embedded document, from its
/// resource name (or, failing that, its internal/embedded paths). Without
/// a usable extension, one is derived from `Content-Type` (else
/// `default_extension`). `None` when nothing usable is left.
pub fn get_sanitized_embedded_file_name(
    metadata: &Metadata,
    default_extension: &str,
    max_length: usize,
) -> Option<String> {
    let path = get_embedded_name(metadata);
    //fName could be a full path or null
    if is_blank(path) {
        return None;
    }
    let mut path = path?.replace('\0', " ");
    if path.starts_with('"') && path.ends_with('"') {
        if path.len() == 1 {
            // Java: "\"".substring(1, 0)
            panic!("Range [1, 0) out of bounds for length 1");
        }
        path = path[1..path.len() - 1].to_string();
    }
    let path = strip_prefix(&path);
    let path = COLONS_BACKSLASHES.replace_all(path, "/");
    let f_name = normalize(get_name(&path));
    let mut extension = get_suffix_from_path(&f_name).to_string();
    if extension == f_name {
        return None;
    }
    let name_part = if java_is_blank(&extension) {
        extension = calculate_extension(metadata, default_extension);
        f_name.clone()
    } else {
        f_name[..f_name.len() - extension.len()].to_string()
    };
    if java_is_blank(&name_part) {
        return None;
    }
    //remove all initial .
    let name_part = LEADING_DOTS.replace(&name_part, "_");
    //defense in depth. We shouldn't need this
    let name_part = DOT_PAIRS.replace_all(&name_part, "_");
    let name_part = SLASHES.replace_all(&name_part, "_");
    let name_part = COLONS.replace_all(&name_part, "_");
    let name_part = java_trim(&name_part);
    if java_is_blank(name_part) {
        return None;
    }
    //if path is > max length, return only the name part
    if java_len(name_part) > max_length {
        return Some(shortened(name_part, &extension, max_length));
    }
    Some(format!("{name_part}{extension}"))
}

/// Like [`get_sanitized_embedded_file_name`] but keeps a relative
/// directory part (embedded resource path first). The result may still
/// need a zip-slip check against the target directory.
pub fn get_sanitized_embedded_file_path(
    metadata: &Metadata,
    default_extension: &str,
    max_length: usize,
) -> Option<String> {
    let path = get_embedded_path(metadata);
    //fName could be a full path or null
    if is_blank(path) {
        return None;
    }
    let path = path?.replace('\0', " ");
    let path = strip_prefix(&path).replace('\\', "/");
    let path = remove_protocol(&path);
    let path = COLONS.replace_all(path, "/");
    let path = FORWARD_SLASHES.replace_all(&path, "/");
    let path = normalize(&path);
    let path = DOT_RUNS.replace_all(&path, ".");
    let path = path.replace("./", "/");
    if java_is_blank(&path) {
        return None;
    }
    let path = path.trim_start_matches('/');
    let path = strip_trailing_slashes(path);
    let f_name = get_name(&path);
    if java_is_blank(f_name) {
        return None;
    }
    let mut rel_path = "";
    if java_len(&path) > java_len(f_name) {
        rel_path = &path[..path.len() - f_name.len() - 1];
    }
    let mut extension = get_suffix_from_path(f_name).to_string();
    if extension == path {
        return Some(extension);
    }
    let name_part = if java_is_blank(&extension) {
        extension = calculate_extension(metadata, default_extension);
        // Java: the whole path, not just the name
        path.clone()
    } else {
        f_name[..f_name.len() - extension.len()].to_string()
    };
    if java_is_blank(&name_part) {
        return None;
    }
    //remove all initial .
    let name_part = LEADING_DOTS.replace(&name_part, "_");
    //defense in depth. We shouldn't need this
    let name_part = DOT_RUNS.replace_all(&name_part, ".");
    let name_part = SLASHES.replace_all(&name_part, "_");
    if java_is_blank(&name_part) {
        return None;
    }
    let ret_path = if java_is_blank(rel_path) {
        format!("{name_part}{extension}")
    } else {
        format!("{rel_path}/{name_part}{extension}")
    };
    //if path is > max length, return only the name part
    if java_len(&ret_path) > max_length {
        if java_len(&name_part) > max_length {
            return Some(shortened(&name_part, &extension, max_length));
        }
        return Some(format!("{name_part}{extension}"));
    }
    Some(ret_path)
}

/// The extension (with its dot) of the `Content-Type` in `metadata`, or
/// `default_value` if it is missing, malformed or has no extension.
pub fn calculate_extension(metadata: &Metadata, default_value: &str) -> String {
    let Some(mime) = metadata.get(&*http_headers::CONTENT_TYPE) else {
        return default_value.to_string();
    };
    // EmbeddedDocumentUtil.normalizeMediaType: image/ocr-png -> image/png
    let mime = match mime.strip_prefix("image/ocr-") {
        Some(rest) => format!("image/{rest}"),
        None => mime.to_string(),
    };
    match MimeTypes::get_default_mime_types().for_name(&mime) {
        Ok(t) if !java_is_blank(t.get_extension()) => t.get_extension().to_string(),
        _ => default_value.to_string(),
    }
}
