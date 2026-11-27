// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.FilenameUtils` (the parts without MIME-type
//! lookups; `getSanitizedEmbeddedFileName`/`Path` and `calculateExtension`
//! need `MimeTypes` and land with phase 2).

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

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
