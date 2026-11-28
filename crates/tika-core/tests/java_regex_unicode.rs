// SPDX-License-Identifier: Apache-2.0

//! `java::regex::JavaRegex` against `java.util.regex` (JDK 21, run in
//! Docker with `fixtures/java_regex/Rx.java`). Each line of
//! `fixtures/java_regex/unicode.tsv` is
//! `flags<TAB>pattern<TAB>text<TAB>matches<TAB>lookingAt<TAB>finds`, or
//! `flags<TAB>pattern<TAB>text<TAB>ERROR` when Java rejects the pattern.
//! `{U+XXXX}` stands for a code point; `finds` lists every `find()` match
//! as its groups joined by `|` (`<null>` for a group that did not take
//! part), the matches joined by ` ; `.

use tika_core::java::regex::JavaRegex;

const CASES: &str = include_str!("fixtures/java_regex/unicode.tsv");

fn decode(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("{U+") {
        out.push_str(&rest[..i]);
        let end = rest[i..].find('}').expect("closing brace") + i;
        let cp = u32::from_str_radix(&rest[i + 3..end], 16).expect("hex");
        out.push(char::from_u32(cp).expect("scalar value"));
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// `Rx.enc`: control chars, C1, U+2028/9, `{` and `|` as `{U+X}`.
fn encode(s: Option<&str>) -> String {
    let Some(s) = s else {
        return "<null>".to_string();
    };
    s.chars()
        .map(|c| {
            let u = u32::from(c);
            if u < 0x20
                || u == 0x7F
                || (0x80..0xA0).contains(&u)
                || u == 0x2028
                || u == 0x2029
                || c == '{'
                || c == '|'
            {
                format!("{{U+{u:X}}}")
            } else {
                c.to_string()
            }
        })
        .collect()
}

fn run(flags: u32, pattern: &str, text: &str) -> String {
    let re = match JavaRegex::compile(pattern, flags) {
        Ok(re) => re,
        Err(_) => return "ERROR".to_string(),
    };
    let mut finds = Vec::new();
    let mut pos = 0;
    while pos <= text.len() {
        let Some(m) = re.find_at(text, pos) else {
            break;
        };
        let groups: Vec<String> = (0..=m.group_count()).map(|i| encode(m.group(i))).collect();
        finds.push(groups.join("|"));
        // after an empty match Java starts one char further on
        pos = if m.end() == m.start() {
            match text[m.end()..].chars().next() {
                Some(c) => m.end() + c.len_utf8(),
                None => text.len() + 1,
            }
        } else {
            m.end()
        };
    }
    format!(
        "{}\t{}\t{}",
        re.matches(text),
        re.looking_at(text),
        finds.join(" ; ")
    )
}

#[test]
fn unicode_cases_match_java() {
    let mut failures = Vec::new();
    for line in CASES.lines() {
        let fields: Vec<&str> = line.splitn(4, '\t').collect();
        let (flags, pattern, text, java) = (fields[0], fields[1], fields[2], fields[3]);
        let actual = run(flags.parse().unwrap(), &decode(pattern), &decode(text));
        if actual != java {
            failures.push(format!(
                "{flags} {pattern:?} on {text:?}\n  java: {java}\n  rust: {actual}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        CASES.lines().count(),
        failures.join("\n")
    );
}

#[test]
fn groups_and_offsets() {
    let re = JavaRegex::new(r"(?<year>\d{4})-(\d\d)?").unwrap();
    let m = re.find("née 2024-x").unwrap();
    assert_eq!("2024-", m.as_str());
    assert_eq!(Some("2024"), m.name("year"));
    assert_eq!(None, m.group(2));
    // byte offsets: "née " is 5 bytes
    assert_eq!((5, 10), (m.start(), m.end()));
    assert_eq!(2, m.group_count());
    assert!(
        re.find_at("2024-01 2025-", 1)
            .is_some_and(|m| m.as_str() == "2025-")
    );
}
