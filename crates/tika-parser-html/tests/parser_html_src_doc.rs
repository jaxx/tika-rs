// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.SrcDocTest`.

mod common;

use common::*;
use tika_core::metadata::tika_core_properties::{self as tcp, EmbeddedResourceType};

// Java: SrcDocTest#testBasic
#[test]
fn test_basic() {
    let metadata_list = get_recursive_metadata("testSrcDoc.html");
    assert_eq!(2, metadata_list.len());
    assert_contains(
        "outside",
        metadata_list[0].get(&*tcp::TIKA_CONTENT).unwrap(),
    );
    assert_contains(
        "this is the iframe content",
        metadata_list[1].get(&*tcp::TIKA_CONTENT).unwrap(),
    );
    assert_eq!(
        Some(EmbeddedResourceType::Inline.to_string().as_str()),
        metadata_list[1].get(&*tcp::EMBEDDED_RESOURCE_TYPE)
    );
}
