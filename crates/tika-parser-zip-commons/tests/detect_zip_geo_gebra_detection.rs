// SPDX-License-Identifier: Apache-2.0

//! Port of `GeoGebraDetectionTest`: no resource name, so the zip entry
//! names decide, not the `*.ggb`/`*.ggs`/`*.ggt` globs.

mod common;

use common::*;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;

fn get_recursive_metadata_without_name(file_name: &str) -> Vec<Metadata> {
    let bytes = std::fs::read(test_document(file_name)).unwrap();
    let mut tis = TikaInputStream::from_stream(
        tika_core::java::io::ByteArrayInputStream::new(bytes),
        None,
        Some(&Metadata::new()),
    );
    get_recursive_metadata_of(&mut tis, Metadata::new())
}

// Java: GeoGebraDetectionTest#testGGBDetection
#[test]
fn test_ggb_detection() {
    let metadata_list = get_recursive_metadata_without_name("testGeoGebra.ggb");
    assert_eq!(
        Some("application/vnd.geogebra.file"),
        content_type(&metadata_list[0])
    );
}

// Java: GeoGebraDetectionTest#testGGSDetection
#[test]
fn test_ggs_detection() {
    let metadata_list = get_recursive_metadata_without_name("testGeoGebraSlides.ggs");
    assert_eq!(
        Some("application/vnd.geogebra.slides"),
        content_type(&metadata_list[0])
    );
}

// Java: GeoGebraDetectionTest#testGGTDetection
#[test]
fn test_ggt_detection() {
    let metadata_list = get_recursive_metadata_without_name("testGeoGebraTool.ggt");
    assert_eq!(
        Some("application/vnd.geogebra.tool"),
        content_type(&metadata_list[0])
    );
}
