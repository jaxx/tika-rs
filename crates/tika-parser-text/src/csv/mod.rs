// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.csv`.

mod commons_csv;
mod csv_result;
mod csv_sniffer;
mod text_and_csv_config;
pub(crate) mod text_and_csv_parser;

pub use csv_result::{CSVParams, CSVResult};
pub use csv_sniffer::CSVSniffer;
pub use text_and_csv_config::TextAndCSVConfig;
pub use text_and_csv_parser::{
    DELIMITER_PROPERTY, NUM_COLUMNS, NUM_ROWS, TextAndCSVParser, csv, tsv,
};
