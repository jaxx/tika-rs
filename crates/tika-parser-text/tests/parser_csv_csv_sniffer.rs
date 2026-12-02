// SPDX-License-Identifier: Apache-2.0

//! Port of `CSVSnifferTest`.

use tika_core::mime::{MediaType, TEXT_HTML, TEXT_PLAIN};
use tika_parser_text::csv::{CSVResult, CSVSniffer};

/// `ImmutableSet.of(',', ';', '\t', '|')`: insertion order.
const DELIMITERS: [char; 4] = [',', ';', '\t', '|'];

const CSV_BASIC: &str =
    "the,quick,brown\tfox\njumped \tover,the\tlazy,\tdog\nand then,ran,down\tthe\tstreet";
const CSV_BASIC2: &str =
    "the;quick;brown\tfox\njumped \tover;the\tlazy;\tdog\nand then;ran;down\tthe\tstreet";
const CSV_BASIC3: &str =
    "the|quick|brown\tfox\njumped \tover|the\tlazy|\tdog\nand then|ran|down\tthe\tstreet";
const TSV_BASIC: &str =
    "the\tquick\tbrown,fox\njumped ,over\tthe,lazy\t,dog\nand then\tran\tdown,the,street";
const CSV_MID_CELL_QUOTE_EXCEPTION: &str =
    "the,quick,brown\"fox\njumped over,the lazy,dog\nand then,ran,down the street";
const ALLOW_SPACES_BEFORE_QUOTE: &str =
    "the,quick,         \"brown\"\"fox\"\njumped over,the lazy,dog\nand then,ran,down the street";
const ALLOW_SPACES_AFTER_QUOTE: &str =
    "the,\"quick\"     ,brown  fox\njumped over,the lazy,dog\nand then,ran,down the street";

/// `sniff(delimiters, bytes, UTF_8)`: the default mark limit's window.
fn sniff(text: &str) -> Vec<CSVResult> {
    let sniffer = CSVSniffer::new(DELIMITERS.to_vec());
    let mut window: Vec<u16> = text.encode_utf16().collect();
    window.truncate(sniffer.mark_limit() as usize);
    sniffer.sniff(&window)
}

// Java: CSVSnifferTest#testCSVBasic
#[test]
fn test_csv_basic() {
    for (text, delimiter) in [
        (CSV_BASIC, ','),
        (CSV_BASIC2, ';'),
        (CSV_BASIC3, '|'),
        (TSV_BASIC, '\t'),
    ] {
        let results = sniff(text);
        assert_eq!(4, results.len());
        assert_eq!(Some(delimiter), results[0].get_delimiter());
    }
}

// Java: CSVSnifferTest#testCSVMidCellQuoteException
#[test]
fn test_csv_mid_cell_quote_exception() {
    assert_eq!(4, sniff(CSV_MID_CELL_QUOTE_EXCEPTION).len());
}

// Java: CSVSnifferTest#testAllowWhiteSpacesAroundAQuote
#[test]
fn test_allow_white_spaces_around_a_quote() {
    for text in [ALLOW_SPACES_BEFORE_QUOTE, ALLOW_SPACES_AFTER_QUOTE] {
        let results = sniff(text);
        assert_eq!(4, results.len());
        assert_eq!(Some(','), results[0].get_delimiter());
    }
}

// Java: CSVSnifferTest#testSort
#[test]
fn test_sort() {
    let mut list = [
        CSVResult::new(0.1, TEXT_HTML.clone(), Some('-')),
        CSVResult::new(0.2, TEXT_PLAIN.clone(), Some(',')),
    ];
    list.sort_by(|a, b| a.compare_to(b));
    assert!((0.2 - list[0].get_confidence()).abs() < 0.00001);
    let _: &MediaType = list[1].get_media_type();
}
