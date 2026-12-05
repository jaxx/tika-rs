// SPDX-License-Identifier: Apache-2.0

//! Port of `FictionBookParserTest`.

mod common;

use common::*;
use tika_parser_xml::FictionBookParser;

// Java: FictionBookParserTest#testFB2
#[test]
fn test_fb2() {
    let (content, _) = parse_body(&FictionBookParser, "test.fb2");
    assert_contains("1812", &content);
}
