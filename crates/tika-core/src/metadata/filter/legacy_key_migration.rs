// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.filter.LegacyKeyMigrationFilter`.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::LazyLock;

use regex::Regex;

use super::{MetadataFilterBase, base_filter};
use crate::error::TikaError;
use crate::metadata::Metadata;
use crate::metadata::tika_core_properties::{LEGACY_TIKA_META_PREFIX, TIKA_META_PREFIX};

/// Java's classpath resource for the bundled table.
pub const DEFAULT_TABLE: &str = "/org/apache/tika/metadata/metadata-migration-3x-4x.json";

/// The bundled table (Tika's `metadata-migration-3x-4x.json`).
const BUNDLED: &str = include_str!("metadata-migration-3x-4x.json");

/// `V4_TO_V3` is egress (4.x output rewritten to 3.x keys); `V3_TO_V4`
/// is ingest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    #[default]
    V4ToV3,
    V3ToV4,
}

/// Java `LegacyKeyMigrationFilter.Config`. `table: None` is the bundled
/// table; Java's classpath resource name for another table is a file path
/// here.
#[derive(Debug, Clone, Default)]
pub struct LegacyKeyMigrationFilterConfig {
    pub direction: Direction,
    pub table: Option<PathBuf>,
}

struct Row {
    v3: String,
    v4: Option<String>,
    egress_only: bool,
}

type Rule = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Rewrites 4.x metadata keys to their 3.x spellings (egress) or back
/// (ingest), from the migration table plus prefix rules for the
/// open-vocabulary families. Unmapped keys pass through; renamed values
/// are written trusted (targets may be reserved `tk:`/`X-TIKA:` keys).
pub struct LegacyKeyMigrationFilter {
    renames: HashMap<String, String>,
    drops: HashSet<String>,
    prefix_rules: Vec<Rule>,
}

impl fmt::Debug for LegacyKeyMigrationFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LegacyKeyMigrationFilter")
            .field("renames", &self.renames.len())
            .field("drops", &self.drops.len())
            .field("prefix_rules", &self.prefix_rules.len())
            .finish()
    }
}

impl Default for LegacyKeyMigrationFilter {
    fn default() -> Self {
        Self::new()
    }
}

static ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\{"v3":"(.*?)","v4":"(.*?)"(,"egressOnly":true)?\}"#).expect("valid")
});

fn unescape(s: &str) -> String {
    s.replace("\\\"", "\"").replace("\\\\", "\\")
}

fn parse_table(json: &str) -> Vec<Row> {
    ROW.captures_iter(json)
        .map(|c| Row {
            v3: unescape(&c[1]),
            v4: Some(unescape(&c[2])),
            egress_only: c.get(3).is_some(),
        })
        .collect()
}

/// 4.x digest keys use the JCA name, 3.x the enum name; MD2/MD5 match.
const DIGEST_ALG_V4_TO_V3: [(&str, &str); 7] = [
    ("SHA-1", "SHA1"),
    ("SHA-256", "SHA256"),
    ("SHA-384", "SHA384"),
    ("SHA-512", "SHA512"),
    ("SHA3-256", "SHA3_256"),
    ("SHA3-384", "SHA3_384"),
    ("SHA3-512", "SHA3_512"),
];

/// A `KeyPrefix` rename: swaps the prefix, the suffix carried through.
fn prefix_swap_rule(
    direction: Direction,
    v4_prefix: &'static str,
    v3_prefix: &'static str,
) -> Rule {
    let (from, to) = match direction {
        Direction::V4ToV3 => (v4_prefix, v3_prefix),
        Direction::V3ToV4 => (v3_prefix, v4_prefix),
    };
    Box::new(move |name| name.strip_prefix(from).map(|rest| format!("{to}{rest}")))
}

/// A family whose 3.x keys were bare: egress strips the 4.x prefix;
/// ingest cannot recognize the family, so the rule is inert.
fn egress_prefix_strip_rule(direction: Direction, v4_prefix: &'static str) -> Rule {
    if direction != Direction::V4ToV3 {
        return Box::new(|_| None);
    }
    Box::new(move |name| name.strip_prefix(v4_prefix).map(str::to_string))
}

// Java `\d` is ASCII
static GEOTOPIC_ALT_V4: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^geotopic:alt-(name|longitude|latitude)([0-9]+)$").expect("valid")
});
static GEOTOPIC_ALT_V3: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^Optional_(NAME|LONGITUDE|LATITUDE)([0-9]+)$").expect("valid"));

/// `geotopic:alt-<word><n>` ↔ `Optional_<WORD><n>`.
fn geotopic_alternate_location_rule(direction: Direction) -> Rule {
    Box::new(move |name| match direction {
        Direction::V4ToV3 => GEOTOPIC_ALT_V4
            .captures(name)
            .map(|c| format!("Optional_{}{}", c[1].to_ascii_uppercase(), &c[2])),
        Direction::V3ToV4 => GEOTOPIC_ALT_V3
            .captures(name)
            .map(|c| format!("geotopic:alt-{}{}", c[1].to_ascii_lowercase(), &c[2])),
    })
}

/// `tk:digest:<jca-alg>[:enc]` ↔ `X-TIKA:digest:<enum-alg>[:enc]`.
fn digest_rule(direction: Direction) -> Rule {
    let v4 = format!("{TIKA_META_PREFIX}digest:");
    let v3 = format!("{LEGACY_TIKA_META_PREFIX}digest:");
    let egress = direction == Direction::V4ToV3;
    let (from, to) = if egress { (v4, v3) } else { (v3, v4) };
    let alg: HashMap<&str, &str> = DIGEST_ALG_V4_TO_V3
        .iter()
        .map(|&(v4, v3)| if egress { (v4, v3) } else { (v3, v4) })
        .collect();
    Box::new(move |name| {
        let rest = name.strip_prefix(from.as_str())?;
        let (a, enc) = match rest.find(':') {
            Some(c) => rest.split_at(c),
            None => (rest, ""),
        };
        Some(format!("{to}{}{enc}", alg.get(a).copied().unwrap_or(a)))
    })
}

impl LegacyKeyMigrationFilter {
    /// The no-arg constructor: the bundled table, egress.
    pub fn new() -> Self {
        Self::from_rows(parse_table(BUNDLED), Direction::V4ToV3)
    }

    /// `LegacyKeyMigrationFilter(Config)`. A table file that cannot be
    /// read fails (Java: `IllegalArgumentException` for a missing
    /// resource, `IllegalStateException` for an unreadable one).
    pub fn from_config(config: LegacyKeyMigrationFilterConfig) -> Result<Self, TikaError> {
        let rows = match &config.table {
            None => parse_table(BUNDLED),
            Some(path) => {
                let json = std::fs::read_to_string(path).map_err(|e| {
                    TikaError::config(format!("migration table not found: {}", path.display()))
                        .with_source(e)
                })?;
                parse_table(&json)
            }
        };
        Ok(Self::from_rows(rows, config.direction))
    }

    /// Java's package-private test hook: a v3 → v4 table, where a `None`
    /// or `"DROPPED"` v4 is a key with no 4.x successor.
    pub fn from_table<'a>(
        table: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
        direction: Direction,
    ) -> Self {
        let rows = table
            .into_iter()
            .map(|(v3, v4)| Row {
                v3: v3.to_string(),
                v4: v4.map(str::to_string),
                egress_only: false,
            })
            .collect();
        Self::from_rows(rows, direction)
    }

    fn from_rows(table: Vec<Row>, direction: Direction) -> Self {
        let mut renames = HashMap::new();
        let mut drops = HashSet::new();
        for row in table {
            let dropped = row.v4.as_deref().is_none_or(|v4| v4 == "DROPPED");
            match direction {
                Direction::V4ToV3 => {
                    if let (false, Some(v4)) = (dropped, row.v4) {
                        renames.insert(v4, row.v3);
                    }
                }
                Direction::V3ToV4 => {
                    if row.egress_only {
                        // ambiguous or unsafe on ingest: the 3.x key passes through
                        continue;
                    }
                    if dropped {
                        drops.insert(row.v3);
                    } else if let Some(v4) = row.v4 {
                        renames.insert(row.v3, v4);
                    }
                }
            }
        }
        let d = direction;
        let prefix_rules = vec![
            digest_rule(d),
            prefix_swap_rule(d, "ner:", "NER_"),
            prefix_swap_rule(d, "envi:", "envi."),
            prefix_swap_rule(d, "ogg:streams-", "streams-"),
            prefix_swap_rule(d, "iwork:", "iworks:"),
            prefix_swap_rule(d, "dif:DIF-", "DIF-"),
            prefix_swap_rule(d, "mdb-prop:", "MDB_PROP:"),
            prefix_swap_rule(d, "mdb-user-prop:", "MDB_USER_PROP:"),
            prefix_swap_rule(d, "mdb-summary-prop:", "MDB_SUMMARY_PROP:"),
            prefix_swap_rule(d, "message:raw-header:", "Message:Raw-Header:"),
            prefix_swap_rule(d, "rtf:pict:", "rtf_pict:"),
            prefix_swap_rule(d, "icc:", "ICC:"),
            prefix_swap_rule(d, "mbox:", "MboxParser-"),
            // bare in 3.x: egress-only strips (flat rows are consulted first)
            egress_prefix_strip_rule(d, "hdf:"),
            egress_prefix_strip_rule(d, "netcdf:"),
            egress_prefix_strip_rule(d, "gdal:"),
            egress_prefix_strip_rule(d, "isatab:"),
            egress_prefix_strip_rule(d, "mp4:"),
            egress_prefix_strip_rule(d, "network:"),
            egress_prefix_strip_rule(d, "audio:"),
            egress_prefix_strip_rule(d, "html:"),
            egress_prefix_strip_rule(d, "img:"),
            prefix_swap_rule(d, "iso19115:keywords:", "Keywords "),
            prefix_swap_rule(d, "iso19115:keywords-type:", "KeywordsType "),
            prefix_swap_rule(d, "iso19115:thesaurus-name-title:", "ThesaurusNameTitle "),
            prefix_swap_rule(
                d,
                "iso19115:thesaurus-name-alternative-title:",
                "ThesaurusNameAlternativeTitle ",
            ),
            geotopic_alternate_location_rule(d),
        ];
        LegacyKeyMigrationFilter {
            renames,
            drops,
            prefix_rules,
        }
    }
}

impl MetadataFilterBase for LegacyKeyMigrationFilter {
    fn filter_metadata(&self, metadata: &mut Metadata) {
        let names: Vec<String> = metadata.names().map(str::to_string).collect();
        for name in &names {
            if self.drops.contains(name) {
                metadata.remove(name.as_str());
                continue;
            }
            let mapped = self
                .renames
                .get(name)
                .cloned()
                .or_else(|| self.prefix_rules.iter().find_map(|rule| rule(name)));
            if let Some(mapped) = mapped
                && &mapped != name
            {
                let values = metadata.get_values(name.as_str()).to_vec();
                metadata.remove(name.as_str());
                for v in &values {
                    metadata.add_trusted(&mapped, v.as_str());
                }
            }
        }
    }
}

base_filter!(
    LegacyKeyMigrationFilter,
    "org.apache.tika.metadata.filter.LegacyKeyMigrationFilter"
);
