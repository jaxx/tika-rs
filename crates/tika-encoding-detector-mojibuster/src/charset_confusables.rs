// SPDX-License-Identifier: Apache-2.0

//! `CharsetConfusables`: charset relationships for lenient evaluation of
//! charset detectors, and for pooling probabilities at inference.
//!
//! Symmetric confusable groups are charsets most real byte sequences
//! decode the same under (ISO-8859-1 / ISO-8859-15 / windows-1252,
//! BOM-less UTF-16 LE / BE, IBM424-ltr / -rtl, KOI8-R / KOI8-U, ...);
//! predicting either is acceptable. Superset chains (GB2312 ⊂ GBK ⊂
//! GB18030, Big5 ⊂ Big5-HKSCS, ...) are directional: predicting the
//! superset of the true charset is safe, the subset is not.
//!
//! Java's groups are `HashSet`s; here they are slices in declaration
//! order. Membership is the same; the member order of
//! [`build_group_indices`] (and so which member wins a tie in
//! [`collapse_groups`]) is the declaration order, not Java's hash order.

use std::collections::HashMap;
use std::sync::LazyLock;

/// `SYMMETRIC_GROUPS`: both directions are lenient matches.
pub const SYMMETRIC_GROUPS: &[&[&str]] = &[
    // Western European: differ only in 8 code points and the C1 range
    &["ISO-8859-1", "ISO-8859-15", "windows-1252"],
    // Central / Eastern European
    &["ISO-8859-2", "windows-1250"],
    // ISO-8859-5 / windows-1251 and ISO-8859-6 / windows-1256 are not
    // confusables: the letters sit at different bytes (TIKA-5019).
    //
    // KOI8: the 32 basic Russian letters sit at the same bytes, so pure
    // Russian text is byte-identical. Lossy: 0xA4 is Ё in KOI8-R and є in
    // KOI8-U, and the Ukrainian letters Ї, І, Є, Ґ differ.
    &["KOI8-R", "KOI8-U"],
    // Greek ISO-8859-7 / windows-1253 are not confusable: 0xB6 is Ά vs ¶
    // (TIKA-5019).
    //
    // Hebrew
    &["ISO-8859-8", "windows-1255"],
    // Turkish / Latin-5
    &["ISO-8859-9", "windows-1254"],
    // Baltic (ISO-8859-4 places most letters elsewhere)
    &["ISO-8859-13", "windows-1257"],
    // UTF-16 without a BOM
    &["UTF-16-LE", "UTF-16-BE"],
    // Hebrew EBCDIC: one code page, two text-reversal conventions; Java
    // has only "IBM424"
    &["IBM424-ltr", "IBM424-rtl", "IBM424"],
    // Arabic EBCDIC, likewise
    &["IBM420-ltr", "IBM420-rtl", "IBM420"],
    // the Thai Windows code page: training label and Java name
    &["windows-874", "x-windows-874"],
    // IBM500 / IBM1047: 247 of 256 mappings shared, the rest rare in prose
    &["IBM500", "IBM1047"],
    // IBM437 / IBM850: IBM437's distinct bytes are box drawing
    &["IBM437", "IBM850"],
];

/// `GROUPS`: the symmetric groups and one flat group per superset chain,
/// for probability collapsing (direction does not matter there).
pub static GROUPS: LazyLock<Vec<&'static [&'static str]>> = LazyLock::new(|| {
    let mut all: Vec<&'static [&'static str]> = SYMMETRIC_GROUPS.to_vec();
    all.push(&["GB2312", "GBK", "GB18030"]);
    all.push(&["Big5", "Big5-HKSCS"]);
    all.push(&["Shift_JIS", "windows-31j"]);
    all.push(&["EUC-KR", "x-windows-949"]);
    all
});

/// `ISO_TO_WINDOWS`: each ISO-8859-X charset's Windows-12XX equivalent.
/// Bytes in `0x80`–`0x9F` are C1 controls in every ISO-8859 part and
/// printable in the Windows code page, so they rule the ISO one out.
pub static ISO_TO_WINDOWS: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    HashMap::from([
        ("ISO-8859-1", "windows-1252"),
        ("ISO-8859-15", "windows-1252"),
        ("ISO-8859-2", "windows-1250"),
        ("ISO-8859-8", "windows-1255"),
        ("ISO-8859-9", "windows-1254"),
        ("ISO-8859-13", "windows-1257"),
    ])
});

/// `SUPERSET_OF`: a charset's immediate superset. Predicting any ancestor
/// of the true charset is a lenient match; a descendant is not.
pub static SUPERSET_OF: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    HashMap::from([
        // Simplified Chinese: GB2312 ⊂ GBK ⊂ GB18030
        ("GB2312", "GBK"),
        ("GBK", "GB18030"),
        // Traditional Chinese
        ("Big5", "Big5-HKSCS"),
        // Java's Shift_JIS decodes as CP932 anyway
        ("Shift_JIS", "windows-31j"),
        // MS949 extends EUC-KR with more Hangul syllables
        ("EUC-KR", "x-windows-949"),
        ("US-ASCII", "UTF-8"),
    ])
});

/// `SBCS_LATIN_FAMILY`: single-byte Latin charsets that may decode a
/// sparse probe byte-identically to windows-1252 (Mojibuster's Latin
/// fallback).
pub const SBCS_LATIN_FAMILY: &[&str] = &[
    "windows-1250",
    "windows-1252",
    "windows-1254",
    "windows-1257",
    "ISO-8859-1",
    "ISO-8859-2",
    "ISO-8859-3",
    "ISO-8859-4",
    "ISO-8859-9",
    "ISO-8859-13",
    "ISO-8859-15",
    "ISO-8859-16",
    "x-MacRoman",
];

/// `WESTERN_LATIN_FAMILY`: the Western European members of
/// [`SBCS_LATIN_FAMILY`] the model leans to on windows-1252's source text;
/// rewriting them to windows-1252 is safe. Central European, Baltic,
/// Turkish and the other Latin regions are deliberately left out.
pub const WESTERN_LATIN_FAMILY: &[&str] = &["x-MacRoman", "IBM850", "ISO-8859-15"];

/// `isLenientMatch(actual, predicted)`: whether predicting `predicted`
/// for a true `actual` is acceptable: equal, symmetric peers, or
/// `predicted` an ancestor of `actual` in [`SUPERSET_OF`].
pub fn is_lenient_match(actual: &str, predicted: &str) -> bool {
    if actual == predicted {
        return true;
    }
    if symmetric_peers_of(actual).contains(&predicted) {
        return true;
    }
    let mut ancestor = SUPERSET_OF.get(actual);
    while let Some(&a) = ancestor {
        if a == predicted {
            return true;
        }
        ancestor = SUPERSET_OF.get(a);
    }
    false
}

/// `symmetricPeersOf(charset)`: the charsets symmetrically confusable
/// with `charset`, without it; empty when it is in no group.
pub fn symmetric_peers_of(charset: &str) -> Vec<&'static str> {
    SYMMETRIC_GROUPS
        .iter()
        .find(|g| g.contains(&charset))
        .map(|g| g.iter().copied().filter(|&c| c != charset).collect())
        .unwrap_or_default()
}

/// `buildGroupIndices(labels)`: per class, the indices of its
/// [`GROUPS`] group's members among `labels` (when two or more are
/// present), else just itself.
pub fn build_group_indices(labels: &[&str]) -> Vec<Vec<usize>> {
    // HashMap.put: a repeated label keeps its last index
    let label_idx: HashMap<&str, usize> = labels.iter().enumerate().map(|(i, &l)| (l, i)).collect();
    let mut result: Vec<Option<Vec<usize>>> = vec![None; labels.len()];
    for group in GROUPS.iter() {
        let members: Vec<usize> = group
            .iter()
            .filter_map(|cs| label_idx.get(cs).copied())
            .collect();
        if members.len() >= 2 {
            for &idx in &members {
                result[idx] = Some(members.clone());
            }
        }
    }
    result
        .into_iter()
        .enumerate()
        .map(|(i, g)| g.unwrap_or_else(|| vec![i]))
        .collect()
}

/// `collapseGroups(probs, groupIndices)`: within each group, the sum of
/// its members' probabilities goes to the highest-scoring member and the
/// others get 0.
pub fn collapse_groups(probs: &[f32], group_indices: &[Vec<usize>]) -> Vec<f32> {
    let mut collapsed = probs.to_vec();
    let mut visited = vec![false; probs.len()];
    for i in 0..probs.len() {
        if visited[i] || group_indices[i].len() <= 1 {
            continue;
        }
        let group = &group_indices[i];
        let mut sum = 0f32;
        let mut best = group[0];
        for &idx in group {
            sum += probs[idx];
            if probs[idx] > probs[best] {
                best = idx;
            }
            visited[idx] = true;
        }
        for &idx in group {
            collapsed[idx] = if idx == best { sum } else { 0.0 };
        }
    }
    collapsed
}
