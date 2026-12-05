// SPDX-License-Identifier: Apache-2.0

//! Java: `org.apache.tika.parser.pkg.PackageParserTest`.
//! `testZipSpecializations` waits on `ZipParser`.

use tika_commons_compress::archivers::{ArchiveStreamFactory, names};
use tika_core::mime::OCTET_STREAM;
use tika_core::parser::{ParseContext, Parser};
use tika_parser_pkg::PackageParser;
use tika_parser_zip_commons::detect::PackageConstants;

// Java: PackageParserTest#testCoverage
#[test]
fn test_coverage() {
    // The archive parsers collectively cover what ArchiveStreamFactory
    // reads; zip, jar and 7z wait on ZipParser and SevenZParser
    let _ = ArchiveStreamFactory::new(Some("UTF-8"));
    let parse_context = ParseContext::new();
    let all_supported_types = PackageParser.get_supported_types(&parse_context);
    for name in ArchiveStreamFactory::get_input_stream_archive_names() {
        let mt = PackageConstants::get_media_type(name);
        assert_ne!(*OCTET_STREAM, mt, "getting octet-stream for: {name}");
        if [names::ZIP, names::JAR, names::SEVEN_Z].contains(name) {
            continue;
        }
        assert!(
            all_supported_types.contains(&mt),
            "Archive parsers should support: {mt}"
        );
    }
}
