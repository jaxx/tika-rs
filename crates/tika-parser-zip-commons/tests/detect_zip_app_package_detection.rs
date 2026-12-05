// SPDX-License-Identifier: Apache-2.0

//! Port of `AppPackageDetectionTest`.

mod common;

use common::*;

const SCORE: &str = "<?xml version=\"1.0\"?><score-partwise version=\"4.0\">";

/// `name=content` entries; a leading `!` stores the entry uncompressed.
fn detect(names: &[&str]) -> String {
    let specs: Vec<(String, Vec<u8>, bool)> = names
        .iter()
        .map(|spec| {
            let stored = spec.starts_with('!');
            let spec = if stored { &spec[1..] } else { spec };
            let (name, content) = spec.split_once('=').unwrap_or((spec, "x"));
            (name.to_string(), content.as_bytes().to_vec(), stored)
        })
        .collect();
    let entries: Vec<(&str, &[u8], bool)> = specs
        .iter()
        .map(|(n, c, s)| (n.as_str(), c.as_slice(), *s))
        .collect();
    detect_bytes(zip_of(&entries))
}

// Java: AppPackageDetectionTest#testAppPackages
#[test]
fn test_app_packages() {
    assert_eq!(
        "model/vnd.usdz+zip",
        detect(&["!model.usdc", "0/baseColor.jpg"])
    );
    assert_eq!(
        "application/x-musescore",
        detect(&[
            "META-INF/container.xml",
            "Song.mscx",
            "Thumbnails/thumbnail.png"
        ])
    );
    let score = format!("score.xml={SCORE}");
    assert_eq!(
        "application/vnd.recordare.musicxml",
        detect(&["META-INF/container.xml", &score])
    );
    assert_eq!(
        "application/x-vnd.corel.draw.document+zip",
        detect(&["content/riffData.cdr", "metadata/metadata.xml"])
    );
    assert_eq!(
        "application/x-powerbi",
        detect(&[
            "Version",
            "[Content_Types].xml",
            "DiagramLayout",
            "Report/Layout"
        ])
    );
    assert_eq!(
        "application/x-extension-fcstd",
        detect(&["Document.xml", "PartShape.brp", "GuiDocument.xml"])
    );
    assert_eq!(
        "application/x-smarttech-notebook",
        detect(&[
            "annotationmetadata/metadata.xml",
            "settings.xml",
            "imsmanifest.xml",
            "metadata.xml",
            "page0.svg"
        ])
    );
    assert_eq!(
        "application/x-anki-package",
        detect(&["collection.anki2", "media"])
    );
    assert_eq!(
        "application/x-fritzing-bundle",
        detect(&["part.x_1.fzp", "sketch.fz", "svg.icon.x_icon.svg"])
    );
    assert_eq!(
        "application/x-scratch-project",
        detect(&["project.json={\"objName\": \"Stage\"}", "0.png", "1.wav"])
    );
    assert_eq!(
        "application/x-scratch-project",
        detect(&[
            "project.json={\"targets\": []}",
            "83a9787d4cb6f3b7632b4ddfebf74367.wav"
        ])
    );
    assert_eq!(
        "application/x-lego-lxf",
        detect(&["IMAGE100.PNG", "IMAGE100.LXFML"])
    );
    assert_eq!(
        "application/x-appinventor-project",
        detect(&[
            "src/appinventor/ai_x/App/Screen1.scm",
            "youngandroidproject/project.properties"
        ])
    );
}

// Java: AppPackageDetectionTest#testLookalikesStayGeneric
#[test]
fn test_lookalikes_stay_generic() {
    // EPUB without a mimetype entry: container.xml points at an OPF
    assert_eq!(
        "application/zip",
        detect(&["META-INF/container.xml", "content.opf", "toc.xml"])
    );
    assert_eq!(
        "application/zip",
        detect(&["project.json", "README.md", "src/index.js"])
    );
    assert_eq!("application/zip", detect(&["project.json"]));
    assert_eq!("application/zip", detect(&["Document.xml", "notes.txt"]));
    assert_eq!(
        "application/zip",
        detect(&["imsmanifest.xml", "settings.xml", "metadata.xml"])
    );
    assert_eq!("application/zip", detect(&["!docs/model.usdc"]));
    // USDZ forbids compression
    assert_eq!(
        "application/zip",
        detect(&["model.usdc", "0/baseColor.jpg"])
    );
    // InDesign IDML without its mimetype entry
    assert_eq!(
        "application/zip",
        detect(&[
            "META-INF/container.xml",
            "designmap.xml=<?xml version=\"1.0\"?><Document/>"
        ])
    );
    assert_eq!(
        "application/zip",
        detect(&["project.json={\"name\": \"x\"}", "0.png"])
    );
}
