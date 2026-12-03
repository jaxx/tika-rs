# tika-parser-text

Port of Java Tika's `tika-parser-text-module`: `TextAndCSVParser` (with its
`CSVSniffer`) and `TXTParser`.

Engine: Java's `TextAndCSVParser` reads cells with commons-csv 1.14.1
(`CSVFormat.EXCEL`). `src/csv/commons_csv.rs` ports that lexer (EXCEL's
subset: no escape, no comments, trailing data and lenient EOF), checked
against Java with `tools/text/CommonsCsvProbe.java`. Rejected: the `csv`
crate, whose quote handling and record rules differ from commons-csv's
(e.g. data after a closing quote, empty lines, a trailing delimiter).

Markdown engine: pulldown-cmark 0.13 (tables, strikethrough) in place of
commonmark-java 0.32; both follow CommonMark 0.31.2. Checked with
`tools/text/MarkdownProbe.java` (2993/3000 random documents match).
Rejected: comrak (heavier, cmark-gfm semantics, extra extensions on by
default) and porting commonmark-java (about 10k lines).

Subtitle engine: none; `SubtitleParser` is Tika's own WebVTT/SubRip
reader, ported line by line, with the regex crate for its patterns
(spelled with ASCII classes to keep Java's `\s`, `\d` and `.`).

Strings engine: none for `Latin1StringsParser` (Tika's own byte scanner,
ported as is); `StringsParser` runs the GNU `strings` binary, as Java does,
through tika-core's `process_utils`.
