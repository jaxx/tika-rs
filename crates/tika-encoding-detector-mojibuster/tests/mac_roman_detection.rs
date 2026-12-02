// SPDX-License-Identifier: Apache-2.0

//! Port of `MacRomanDetectionTest`.

mod common;

use common::get_bytes;
use tika_core::detect::EncodingDetector;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;
use tika_encoding_detector_mojibuster::MojibusterEncodingDetector;

// Java: MacRomanDetectionTest#curlyQuotesStayMacRoman
/// MacRoman curly quotes (0xD2-0xD5) are letters (Ò Ó Ô Õ) in windows-1252;
/// the model's MacRoman call must not be rewritten to windows-1252 on that
/// account.
#[test]
fn curly_quotes_stay_mac_roman() {
    let probe = get_bytes(
        "<html><body><p>The Earth’s climate system is driven by energy from the Sun. \
         Scientists call this the “greenhouse effect”, and it’s why the planet \
         doesn’t freeze at night. The ‘carbon cycle’ moves carbon between the \
         atmosphere, the oceans and the land; it isn’t a closed loop, and today’s \
         emissions add to it faster than it can respond.</p></body></html>",
        "x-MacRoman",
    );
    let mut tis = TikaInputStream::from_bytes(probe);
    let results = MojibusterEncodingDetector::new()
        .unwrap()
        .detect(
            Some(&mut tis),
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap();
    assert!(!results.is_empty());
    assert_eq!("x-MacRoman", results[0].get_charset().name(), "{results:?}");
}
