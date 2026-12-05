// SPDX-License-Identifier: Apache-2.0

//! `AppPackageDetector`: application packages known by their entry names
//! (and, for MusicXML and Scratch, a sniff of their root files).

use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::sync::LazyLock;

use regex::Regex;
use tika_commons_compress::archivers::zip::{STORED, ZipArchiveEntry, ZipFile};
use tika_core::io::TikaInputStream;
use tika_core::mime::MediaType;

use super::{StreamingDetectContext, ZipContainerDetector, application};

const MAX_NAMES: usize = 10000;
const SNIFF_BYTES: u64 = 4096;
const MAX_SNIFFS: usize = 16;

/// Java's `\b` (ASCII word characters).
static MUSICXML_ROOT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<score-(?:partwise|timewise)(?-u:\b)").expect("valid pattern"));
// Scratch 2 numbers its assets; Scratch 3 names them by md5
static SCRATCH_PROJECT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""(?:targets|objName)""#).expect("valid pattern"));
static SCRATCH_ASSET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[0-9]+|[0-9a-f]{32})\.(?:png|svg|jpg|jpeg|gif|bmp|wav|mp3)$")
        .expect("valid pattern")
});

/// `AppPackageDetector`.
#[derive(Debug, Default)]
pub struct AppPackageDetector;

/// `Names`: the entry names in order, the sniffed heads of some, and
/// whether the first entry is stored.
#[derive(Default)]
struct Names {
    list: Vec<String>,
    sniffed: HashMap<String, String>,
    first_stored: bool,
}

impl Names {
    fn add(&mut self, entry: &ZipArchiveEntry) {
        if self.list.is_empty() {
            self.first_stored = entry.get_method() == STORED;
        }
        self.list.push(entry.get_name().to_string());
    }

    fn any_sniff(&self, which: impl Fn(&str) -> bool, pattern: &Regex) -> bool {
        self.sniffed
            .iter()
            .any(|(k, v)| which(k) && pattern.is_match(v))
    }
}

/// Root XML files (a MusicXML score) and `project.json` (Scratch) are
/// checked by content.
fn sniffs(name: &str) -> bool {
    if name.contains('/') || name.contains('\\') {
        return false;
    }
    let lc = name.to_lowercase();
    lc == "project.json" || lc.ends_with(".xml") || lc.ends_with(".musicxml")
}

/// `head(is)`: the first 4096 bytes as ISO-8859-1.
fn head(is: &mut dyn Read) -> io::Result<String> {
    let mut bytes = Vec::new();
    is.take(SNIFF_BYTES).read_to_end(&mut bytes)?;
    Ok(bytes.iter().map(|&b| char::from(b)).collect())
}

/// `detect(Names)`.
fn decide(found: &Names) -> Option<MediaType> {
    let entry_names = &found.list;
    let first = entry_names.first()?;
    let mut names: HashSet<String> = HashSet::new();
    let mut root_exts: HashSet<String> = HashSet::new();
    let mut opf = false;
    let mut annotation_metadata = false;
    let mut scratch_assets_only = true;
    for raw in entry_names {
        let name = raw.replace('\\', "/");
        let lc = name.to_lowercase();
        opf |= lc.ends_with(".opf");
        annotation_metadata |= name.starts_with("annotationmetadata/");
        if !name.contains('/') {
            if let Some(dot) = lc.rfind('.').filter(|&d| d > 0) {
                root_exts.insert(lc[dot..].to_string());
            }
            if name != "project.json" && !SCRATCH_ASSET.is_match(&lc) {
                scratch_assets_only = false;
            }
        } else {
            scratch_assets_only = false;
        }
        names.insert(name);
    }
    let has = |n: &str| names.contains(n);
    // the package's first file is its root USD layer, stored uncompressed
    let first = first.to_lowercase();
    if found.first_stored
        && !first.contains('/')
        && (first.ends_with(".usdc") || first.ends_with(".usda") || first.ends_with(".usd"))
    {
        return MediaType::parse("model/vnd.usdz+zip");
    }
    if has("META-INF/container.xml") {
        if root_exts.contains(".mscx") {
            return Some(application("x-musescore"));
        }
        // EPUB and IDML share META-INF/container.xml; a MusicXML package
        // holds a score
        if !opf && found.any_sniff(|n| n != "project.json", &MUSICXML_ROOT) {
            return Some(application("vnd.recordare.musicxml"));
        }
    }
    if has("content/riffData.cdr") {
        return Some(application("x-vnd.corel.draw.document+zip"));
    }
    if has("Version") && has("Report/Layout") && has("DiagramLayout") {
        return Some(application("x-powerbi"));
    }
    if has("Document.xml") && (has("GuiDocument.xml") || root_exts.contains(".brp")) {
        return Some(application("x-extension-fcstd"));
    }
    if has("imsmanifest.xml") && has("settings.xml") && has("metadata.xml") && annotation_metadata {
        return Some(application("x-smarttech-notebook"));
    }
    if has("collection.anki2") || has("collection.anki21") || has("collection.anki21b") {
        return Some(application("x-anki-package"));
    }
    if root_exts.contains(".fz") && root_exts.contains(".fzp") {
        return Some(application("x-fritzing-bundle"));
    }
    if has("project.json")
        && scratch_assets_only
        && names.len() > 1
        && found.any_sniff(|n| n == "project.json", &SCRATCH_PROJECT)
    {
        return Some(application("x-scratch-project"));
    }
    if has("IMAGE100.LXFML") {
        return Some(application("x-lego-lxf"));
    }
    if has("youngandroidproject/project.properties") {
        return Some(application("x-appinventor-project"));
    }
    None
}

impl ZipContainerDetector for AppPackageDetector {
    fn detect(&self, zip: &ZipFile, _tis: &mut TikaInputStream) -> io::Result<Option<MediaType>> {
        let mut names = Names::default();
        for entry in zip.get_entries_in_physical_order() {
            if names.list.len() >= MAX_NAMES {
                break;
            }
            names.add(entry);
            if names.sniffed.len() < MAX_SNIFFS && sniffs(entry.get_name()) {
                // a failure is swallowed
                if let Ok(h) = zip.get_input_stream(entry).and_then(|mut is| head(&mut is)) {
                    names.sniffed.insert(entry.get_name().to_string(), h);
                }
            }
        }
        Ok(decide(&names))
    }

    fn streaming_detect_update(
        &self,
        zae: &ZipArchiveEntry,
        zis: &mut dyn Read,
        detect_context: &mut StreamingDetectContext,
    ) -> io::Result<Option<MediaType>> {
        let names = detect_context.get_or_insert_with(Names::default);
        if names.list.len() < MAX_NAMES {
            names.add(zae);
            if names.sniffed.len() < MAX_SNIFFS && sniffs(zae.get_name()) {
                // a failure is swallowed
                if let Ok(h) = head(zis) {
                    names.sniffed.insert(zae.get_name().to_string(), h);
                }
            }
        }
        Ok(None)
    }

    fn streaming_detect_final(
        &self,
        detect_context: &mut StreamingDetectContext,
    ) -> Option<MediaType> {
        detect_context.get::<Names>().and_then(decide)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.zip.AppPackageDetector"
    }
}
