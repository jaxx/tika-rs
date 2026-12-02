# tika-parser-text

Port of Java Tika's `tika-parser-text-module`: `TextAndCSVParser` (with its
`CSVSniffer`) and `TXTParser`.

Engine: Java's `TextAndCSVParser` reads cells with commons-csv 1.14.1
(`CSVFormat.EXCEL`). `src/csv/commons_csv.rs` ports that lexer (EXCEL's
subset: no escape, no comments, trailing data and lenient EOF), checked
against Java with `tools/text/CommonsCsvProbe.java`. Rejected: the `csv`
crate, whose quote handling and record rules differ from commons-csv's
(e.g. data after a closing quote, empty lines, a trailing delimiter).
