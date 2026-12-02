// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.csv.TextAndCSVParser`.

use std::collections::BTreeSet;
use std::io;
use std::sync::{Arc, LazyLock};

use tika_core::detect::{AutoDetectReader, EncodingDetector};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::java::io::{InputStreamReader, Reader};
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::{Metadata, Property, http_headers, tika_core_properties as tcp};
use tika_core::mime::{MediaType, TEXT_PLAIN};
use tika_core::parser::{AbstractEncodingDetectorParser, ParseContext, Parser};
use tika_core::sax::{ContentHandler, XhtmlContentHandler};

use crate::csv::commons_csv::{CsvParser, validate_excel_delimiter};
use crate::csv::{CSVParams, CSVSniffer, TextAndCSVConfig};

const CHARSET: &str = "charset";
const DELIMITER: &str = "delimiter";

/// `TextAndCSVParser.CSV`: `text/csv`.
pub fn csv() -> MediaType {
    MediaType::new("text", "csv")
}

/// `TextAndCSVParser.TSV`: `text/tsv`.
pub fn tsv() -> MediaType {
    MediaType::new("text", "tsv")
}

/// `DELIMITER_PROPERTY`: `csv:delimiter`, the delimiter's name.
pub static DELIMITER_PROPERTY: LazyLock<Property> =
    LazyLock::new(|| Property::external_text("csv:delimiter"));

/// `NUM_COLUMNS`: `csv:num-columns`, the first row's cell count.
pub static NUM_COLUMNS: LazyLock<Property> =
    LazyLock::new(|| Property::external_integer("csv:num-columns"));

/// `NUM_ROWS`: `csv:num-rows`, the row count of a fully read table.
pub static NUM_ROWS: LazyLock<Property> =
    LazyLock::new(|| Property::external_integer("csv:num-rows"));

fn supported_types() -> BTreeSet<MediaType> {
    [csv(), tsv(), TEXT_PLAIN.clone()].into_iter().collect()
}

/// `isCSVOrTSV(mediaType)`.
fn is_csv_or_tsv(media_type: Option<&MediaType>) -> bool {
    media_type.is_some_and(|m| {
        let base = m.base_type();
        base == tsv() || base == csv()
    })
}

/// Java's `NullPointerException`, for the paths where Java dereferences
/// a null media type.
fn null_pointer() -> TikaError {
    TikaError::Runtime {
        class_name: "java.lang.NullPointerException",
        message: String::new(),
    }
}

/// `TextAndCSVParser`: unless the user overrides the content type, decides
/// whether a text is plain text, CSV or TSV ([`CSVSniffer`]). A table
/// becomes `<table>` rows of cells; anything else is one `<p>`. Handles
/// `text/plain`, `text/csv` and `text/tsv`; a text detected as another
/// `text/plain` subtype (`text/x-vcalendar`) keeps that type.
#[derive(Debug, Clone, Default)]
pub struct TextAndCSVParser {
    encoding_detector: AbstractEncodingDetectorParser,
    default_config: TextAndCSVConfig,
}

impl TextAndCSVParser {
    /// `new TextAndCSVParser()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `new TextAndCSVParser(textAndCSVConfig)`.
    pub fn with_config(config: TextAndCSVConfig) -> Self {
        TextAndCSVParser {
            encoding_detector: AbstractEncodingDetectorParser::new(),
            default_config: config,
        }
    }

    /// `new TextAndCSVParser(encodingDetector)`.
    pub fn with_encoding_detector(encoding_detector: Arc<dyn EncodingDetector>) -> Self {
        TextAndCSVParser {
            encoding_detector: AbstractEncodingDetectorParser::with_encoding_detector(
                encoding_detector,
            ),
            default_config: TextAndCSVConfig::default(),
        }
    }

    /// `getOverride`: the type, charset and delimiter the user's
    /// `tk:content-type-override` names.
    fn get_override(metadata: &Metadata, config: &TextAndCSVConfig) -> CSVParams {
        let Some(media_type) = metadata
            .get(&*tcp::CONTENT_TYPE_USER_OVERRIDE)
            .and_then(MediaType::parse)
        else {
            return CSVParams::default();
        };
        // Java swallows only UnsupportedCharsetException; here an illegal
        // name is swallowed too
        let charset = media_type
            .parameters()
            .get(CHARSET)
            .and_then(|c| Charset::for_name(c).ok());
        if !is_csv_or_tsv(Some(&media_type)) {
            return CSVParams {
                media_type: Some(media_type),
                delimiter: None,
                charset,
            };
        }
        let delimiter = media_type.parameters().get(DELIMITER).and_then(|name| {
            if let Some(&d) = config.get_name_to_delimiter_map().get(name) {
                return Some(d);
            }
            // Java: one UTF-16 unit
            let mut units = name.encode_utf16();
            match (units.next(), units.next()) {
                (Some(_), None) => name.chars().next(),
                _ => None,
            }
        });
        CSVParams {
            media_type: Some(media_type),
            delimiter,
            charset,
        }
    }

    /// `detect`: what the override left open — charset by the encoding
    /// detector, delimiter and type by the sniffer — and the reader.
    fn detect<'a>(
        &self,
        params: &mut CSVParams,
        config: &TextAndCSVConfig,
        tis: &'a mut TikaInputStream,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> Result<TextReader<'a>, TikaError> {
        // a type already identified as neither text, csv nor tsv: no
        // sniffing
        if let Some(s) = metadata.get(&*http_headers::CONTENT_TYPE) {
            let media_type = MediaType::parse(s).ok_or_else(null_pointer)?;
            if !supported_types().contains(&media_type.base_type()) {
                params.media_type = Some(media_type);
                let detector = self.encoding_detector.get_encoding_detector_for(context);
                let r = AutoDetectReader::new(tis, metadata, detector.as_ref())?;
                return Ok(TextReader::new(Source::Auto(r)));
            }
        }
        let mut reader = match params.charset {
            None => {
                let detector = self.encoding_detector.get_encoding_detector_for(context);
                let r = AutoDetectReader::new(tis, metadata, detector.as_ref())?;
                params.charset = Some(r.get_charset());
                let reader = TextReader::new(Source::Auto(r));
                if params.is_complete() {
                    return Ok(reader);
                }
                reader
            }
            Some(charset) => TextReader::new(Source::Plain(input_stream_reader(tis, charset)?)),
        };
        if params.delimiter.is_none()
            && (params.media_type.is_none() || is_csv_or_tsv(params.media_type.as_ref()))
        {
            let delimiters = config
                .get_delimiter_to_name_map()
                .iter()
                .map(|(c, _)| *c)
                .collect();
            let sniffer = CSVSniffer::with_limits(
                config.get_mark_limit(),
                delimiters,
                config.get_min_confidence(),
            );
            let window = reader.mark_window(sniffer.mark_limit())?;
            let result = sniffer.get_best(&window);
            params.media_type = Some(result.get_media_type().clone());
            params.delimiter = result.get_delimiter();
        }
        Ok(reader)
    }

    /// `updateMetadata`: `Content-Type` with the charset (and, for a table,
    /// the delimiter's name), and `Content-Encoding`.
    fn update_metadata(
        params: &CSVParams,
        metadata: &mut Metadata,
        config: &TextAndCSVConfig,
    ) -> Result<(), TikaError> {
        let params_type = params.media_type.as_ref().ok_or_else(null_pointer)?;
        let media_type = if params_type.base_type() == *TEXT_PLAIN {
            Some(TEXT_PLAIN.clone())
        } else if let Some(d) = params.delimiter {
            Some(if d == '\t' { tsv() } else { csv() })
        } else {
            match metadata.get(&*http_headers::CONTENT_TYPE) {
                Some(s) => Some(MediaType::parse(s).ok_or_else(null_pointer)?),
                None => None,
            }
        };
        let mut attrs: Vec<(&str, String)> = Vec::new();
        if let Some(charset) = params.charset {
            attrs.push((CHARSET, charset.name().to_string()));
            // deprecated, see TIKA-431
            metadata.set(&http_headers::CONTENT_ENCODING, charset.name());
        }
        if media_type.as_ref() != Some(&*TEXT_PLAIN)
            && let Some(d) = params.delimiter
        {
            let name = match config.delimiter_name(d) {
                Some(n) => n.to_string(),
                // Java: Integer.toString((int) delimiter)
                None => (d as u32).to_string(),
            };
            attrs.push((DELIMITER, name));
        }
        let media_type = media_type.ok_or_else(null_pointer)?;
        metadata.set(
            &http_headers::CONTENT_TYPE,
            media_type.with_parameters(attrs).as_str(),
        );
        Ok(())
    }

    fn parse_internal(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let config = context
            .get::<TextAndCSVConfig>()
            .unwrap_or(&self.default_config)
            .clone();
        let mut params = Self::get_override(metadata, &config);
        let (mut reader, charset) = if !params.is_complete() {
            let reader = self.detect(&mut params, &config, tis, metadata, context)?;
            let charset = match params.charset {
                Some(c) => c,
                None => reader.auto_charset().ok_or_else(null_pointer)?,
            };
            (reader, charset)
        } else {
            let charset = params.charset.expect("complete");
            let reader = TextReader::new(Source::Plain(input_stream_reader(tis, charset)?));
            (reader, charset)
        };
        Self::update_metadata(&params, metadata, &config)?;
        // text, or a non-csv/tsv kind of text
        let delimiter = match (&params.media_type, params.delimiter) {
            (Some(m), Some(d)) if is_csv_or_tsv(Some(m)) => d,
            (Some(m), None) if is_csv_or_tsv(Some(m)) => return Err(null_pointer()),
            _ => return handle_text(&mut reader, charset, handler, metadata, context),
        };
        validate_excel_delimiter(delimiter)?;
        metadata.set(&DELIMITER_PROPERTY, config.delimiter_name(delimiter));
        // Java sets the counts while writing; the head is written at the
        // table's start, so setting them afterwards changes nothing
        let mut num_columns = None;
        let mut num_rows = None;
        let result = write_table(
            &mut reader,
            delimiter,
            handler,
            metadata,
            context,
            &mut num_columns,
            &mut num_rows,
        );
        if let Some(n) = num_columns {
            metadata.set_int(&NUM_COLUMNS, n);
        }
        if let Some(n) = num_rows {
            metadata.set_int(&NUM_ROWS, n);
        }
        result
    }
}

/// The table: a `<tr>` per record, a `<td>` per cell.
fn write_table(
    reader: &mut TextReader<'_>,
    delimiter: char,
    handler: &mut dyn ContentHandler,
    metadata: &Metadata,
    context: &ParseContext,
    num_columns: &mut Option<i32>,
    num_rows: &mut Option<i32>,
) -> Result<(), TikaError> {
    let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
    let mut parser = CsvParser::new(reader, delimiter);
    xhtml.start_document()?;
    xhtml.start_element_named("table")?;
    let mut total_rows = 0;
    // commons-csv's iterator rethrows an IOException unchecked; EXCEL's
    // lexer raises none of its own ("encapsulated"), so Java's recovery
    // path for those cannot be reached
    while let Some(row) = parser
        .next_record()
        .map_err(|e| TikaError::tika("exception parsing the csv").with_source(e))?
    {
        xhtml.start_element_named("tr")?;
        for cell in &row {
            xhtml.start_element_named("td")?;
            xhtml.characters_str(cell.as_str())?;
            xhtml.end_element_named("td")?;
        }
        xhtml.end_element_named("tr")?;
        if total_rows == 0 {
            *num_columns = Some(row.len() as i32);
        }
        total_rows += 1;
    }
    *num_rows = Some(total_rows);
    xhtml.end_element_named("table")?;
    xhtml.end_document()?;
    Ok(())
}

/// `handleText(reader, charset, ...)`: `Content-Type` keeps the incoming
/// type (a `text/plain` subtype stays) with the charset; the text is one
/// `<p>`.
fn handle_text(
    reader: &mut dyn Reader,
    charset: Charset,
    handler: &mut dyn ContentHandler,
    metadata: &mut Metadata,
    context: &ParseContext,
) -> Result<(), TikaError> {
    set_text_content_type(metadata, charset);
    let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
    xhtml.start_document()?;
    xhtml.start_element_named("p")?;
    write_text(reader, &mut xhtml)?;
    xhtml.end_element_named("p")?;
    xhtml.end_document()?;
    Ok(())
}

/// `Content-Type`: the incoming type (else `text/plain`) with `charset`;
/// `Content-Encoding`: the charset (deprecated, TIKA-431).
pub(crate) fn set_text_content_type(metadata: &mut Metadata, charset: Charset) {
    let media_type = metadata
        .get(&*http_headers::CONTENT_TYPE)
        .and_then(MediaType::parse)
        .unwrap_or_else(|| TEXT_PLAIN.clone());
    let content_type = media_type.with_param(CHARSET, charset.name());
    metadata.set(&http_headers::CONTENT_TYPE, content_type.as_str());
    metadata.set(&http_headers::CONTENT_ENCODING, charset.name());
}

/// The text in 4096-char reads, as characters.
pub(crate) fn write_text(
    reader: &mut dyn Reader,
    xhtml: &mut XhtmlContentHandler<'_, '_>,
) -> Result<(), TikaError> {
    let mut buffer = String::new();
    loop {
        buffer.clear();
        if reader.read_chars(&mut buffer, 4096)? == 0 {
            return Ok(());
        }
        xhtml.characters_str(buffer.as_str())?;
    }
}

/// `new BufferedReader(new InputStreamReader(tis, charset))`.
fn input_stream_reader(
    tis: &mut TikaInputStream,
    charset: Charset,
) -> Result<InputStreamReader<&mut TikaInputStream>, TikaError> {
    InputStreamReader::new(tis, charset).ok_or_else(|| TikaError::Runtime {
        class_name: "java.io.UnsupportedEncodingException",
        message: charset.name().to_string(),
    })
}

/// The reader `detect` returns: an `AutoDetectReader` or a plain decoder.
enum Source<'a> {
    Auto(AutoDetectReader<'a>),
    Plain(InputStreamReader<&'a mut TikaInputStream>),
}

/// The text source, with Java's `mark`/`reset` for the sniffer: chars read
/// for the sniff window are replayed first.
struct TextReader<'a> {
    source: Source<'a>,
    replay: String,
    replay_pos: usize,
}

impl<'a> TextReader<'a> {
    fn new(source: Source<'a>) -> Self {
        TextReader {
            source,
            replay: String::new(),
            replay_pos: 0,
        }
    }

    /// The `AutoDetectReader`'s charset, if that is the source.
    fn auto_charset(&self) -> Option<Charset> {
        match &self.source {
            Source::Auto(r) => Some(r.get_charset()),
            Source::Plain(_) => None,
        }
    }

    fn source_read(&mut self, out: &mut String, max: usize) -> io::Result<usize> {
        match &mut self.source {
            Source::Auto(r) => r.read_chars(out, max),
            Source::Plain(r) => r.read_chars(out, max),
        }
    }

    /// `mark(limit)`, read up to `limit` chars, `reset()`: the window as
    /// UTF-16 units (a pair split at the limit leaves its high half).
    fn mark_window(&mut self, limit: i32) -> io::Result<Vec<u16>> {
        let limit = limit.max(0) as usize;
        let mut units: Vec<u16> = Vec::new();
        let mut read = String::new();
        while units.len() < limit {
            let start = read.len();
            if self.source_read(&mut read, 8192)? == 0 {
                break;
            }
            units.extend(read[start..].encode_utf16());
        }
        units.truncate(limit);
        self.replay = read;
        self.replay_pos = 0;
        Ok(units)
    }
}

impl Reader for TextReader<'_> {
    fn read_chars(&mut self, out: &mut String, max: usize) -> io::Result<usize> {
        if self.replay_pos < self.replay.len() {
            let rest = &self.replay[self.replay_pos..];
            let end = rest.char_indices().nth(max).map_or(rest.len(), |(i, _)| i);
            out.push_str(&rest[..end]);
            self.replay_pos += end;
            return Ok(rest[..end].chars().count());
        }
        self.source_read(out, max)
    }
}

impl Parser for TextAndCSVParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        supported_types()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.parse_internal(tis, handler, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.csv.TextAndCSVParser"
    }

    fn as_encoding_detector_parser(&self) -> Option<&AbstractEncodingDetectorParser> {
        Some(&self.encoding_detector)
    }
}
