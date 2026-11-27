// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.{Clause, AndClause, OrClause,
//! MinShouldMatchClause, MagicMatch}`.

use std::fmt;
use std::sync::{Arc, OnceLock};

use crate::detect::MagicDetector;
use crate::mime::MediaType;

/// A magic clause from `tika-mimetypes.xml`. Java's `Clause` interface
/// and its implementations; `Magic` (also a `Clause` in Java) is its own
/// type, since it is only ever the root of a tree.
#[derive(Debug, Clone)]
pub enum Clause {
    /// `AndClause`: every clause matches. The reader builds it from a
    /// `<match>` and its nested matches.
    And(Vec<Clause>),
    /// `OrClause`: any clause matches.
    Or(Vec<Clause>),
    /// `MinShouldMatchClause`: at least `min` clauses match.
    MinShouldMatch { min: i32, clauses: Vec<Clause> },
    /// `MagicMatch`: one `<match>` element.
    Match(MagicMatch),
}

impl Clause {
    /// `new AndClause(clauses...)`.
    pub fn and(first: Clause, second: Clause) -> Self {
        Clause::And(vec![first, second])
    }

    /// `new OrClause(clauses)`.
    pub fn or(clauses: Vec<Clause>) -> Self {
        Clause::Or(clauses)
    }

    /// `new MinShouldMatchClause(min, clauses)`; panics with Java's
    /// `IllegalArgumentException` messages.
    pub fn min_should_match(min: i32, clauses: Vec<Clause>) -> Self {
        if clauses.is_empty() {
            panic!("clauses must be not null with size > 0");
        }
        let n = clauses.len();
        if i64::from(min) > n as i64 {
            panic!("min ({min}) cannot be > clauses.size ({n})");
        } else if min <= 0 {
            panic!("min cannot be <= 0: {min}");
        }
        Clause::MinShouldMatch { min, clauses }
    }

    /// `eval(data)`: whether `data` (the start of a document) matches.
    pub fn eval(&self, data: &[u8]) -> bool {
        match self {
            Clause::And(clauses) => clauses.iter().all(|c| c.eval(data)),
            Clause::Or(clauses) => clauses.iter().any(|c| c.eval(data)),
            Clause::MinShouldMatch { min, clauses } => {
                let mut matches = 0;
                for clause in clauses {
                    if clause.eval(data) {
                        matches += 1;
                        if matches >= *min {
                            return true;
                        }
                    }
                }
                false
            }
            Clause::Match(m) => m.eval(data),
        }
    }

    /// `size()`: the pattern length (`And` sums, `Or` and `MinShouldMatch`
    /// take the maximum).
    pub fn size(&self) -> usize {
        match self {
            Clause::And(clauses) => clauses.iter().map(Clause::size).sum(),
            Clause::Or(clauses) | Clause::MinShouldMatch { clauses, .. } => {
                clauses.iter().map(Clause::size).max().unwrap_or(0)
            }
            Clause::Match(m) => m.size(),
        }
    }
}

/// Java's `List.toString` / `Arrays.toString`: `[a, b]`.
fn write_list(f: &mut fmt::Formatter<'_>, clauses: &[Clause]) -> fmt::Result {
    f.write_str("[")?;
    for (i, c) in clauses.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{c}")?;
    }
    f.write_str("]")
}

impl fmt::Display for Clause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Clause::And(clauses) => {
                f.write_str("and")?;
                write_list(f, clauses)
            }
            Clause::Or(clauses) => {
                f.write_str("or")?;
                write_list(f, clauses)
            }
            Clause::MinShouldMatch { min, clauses } => {
                write!(f, "minShouldMatch (min: {min}) ")?;
                write_list(f, clauses)
            }
            Clause::Match(m) => write!(f, "{m}"),
        }
    }
}

/// `MagicMatch`: the attributes of one `<match>` element. The
/// `MagicDetector` is parsed on first use (so a malformed match only
/// panics when evaluated, as Java throws then); clones share it, as Java
/// shares the object.
#[derive(Debug, Clone)]
pub struct MagicMatch {
    media_type: MediaType,
    type_: String,
    offset: Option<String>,
    value: Option<String>,
    mask: Option<String>,
    detector: Arc<OnceLock<MagicDetector>>,
}

impl MagicMatch {
    pub fn new(
        media_type: MediaType,
        type_: &str,
        offset: Option<&str>,
        value: Option<&str>,
        mask: Option<&str>,
    ) -> Self {
        MagicMatch {
            media_type,
            type_: type_.to_string(),
            offset: offset.map(str::to_string),
            value: value.map(str::to_string),
            mask: mask.map(str::to_string),
            detector: Arc::new(OnceLock::new()),
        }
    }

    fn detector(&self) -> &MagicDetector {
        self.detector.get_or_init(|| {
            MagicDetector::parse(
                self.media_type.clone(),
                &self.type_,
                self.offset.as_deref(),
                self.value.as_deref(),
                self.mask.as_deref(),
            )
        })
    }

    pub fn eval(&self, data: &[u8]) -> bool {
        self.detector().matches(data)
    }

    pub fn size(&self) -> usize {
        self.detector().get_length()
    }
}

impl fmt::Display for MagicMatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = |v: &Option<String>| v.clone().unwrap_or_else(|| "null".to_string());
        write!(
            f,
            "{} {} {} {} {}",
            self.media_type,
            self.type_,
            s(&self.offset),
            s(&self.value),
            s(&self.mask)
        )
    }
}
