// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.external.ExternalParser`.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, OnceLock};

use crate::config::ParseTimeout;
use crate::error::TikaError;
use crate::io::{IsolatedInput, TemporaryResources, TikaInputStream};
use crate::metadata::{Metadata, external_process};
use crate::mime::MediaType;
use crate::parser::external::ExternalParserConfig;
use crate::parser::regex_capture_parser::read_lines;
use crate::parser::{ParseContext, Parser};
use crate::sax::{BodyContentHandler, ContentHandler, DefaultHandler, XhtmlContentHandler};
use crate::utils::process_utils;

/// `ExternalParser`: runs an external program (ffmpeg, exiftool, sox, ...)
/// on the document and reads text and metadata from what it leaves: each
/// of stdout, stderr and an output file may go through a parser of its
/// own, and `contentSource` picks the one that gives the XHTML content. A
/// `checkCommandLine` checks, once, that the program is there; until it
/// passes the parser supports nothing.
pub struct ExternalParser {
    config: ExternalParserConfig,
    supported_types: BTreeSet<MediaType>,
    /// `checkCmd` and `checkErrorCodes`; `None` when no check is
    /// configured (always available)
    check: Option<(Vec<String>, Vec<i32>)>,
    check_result: OnceLock<bool>,
}

impl Default for ExternalParser {
    /// `new ExternalParser()`: nothing to run.
    fn default() -> Self {
        Self::new(ExternalParserConfig::default())
    }
}

impl ExternalParser {
    /// `DEFAULT_TIMEOUT_MILLIS`.
    pub const DEFAULT_TIMEOUT_MILLIS: i64 = 60000;
    /// `INPUT_FILE_TOKEN`: replaced by the document's path.
    pub const INPUT_FILE_TOKEN: &'static str = "${INPUT_FILE}";
    /// `OUTPUT_FILE_TOKEN`: replaced by a temporary file for the output.
    pub const OUTPUT_FILE_TOKEN: &'static str = "${OUTPUT_FILE}";

    /// `new ExternalParser(config)`. A supported type that does not parse
    /// is dropped (Java keeps a `null` in the set).
    pub fn new(config: ExternalParserConfig) -> Self {
        let supported_types = config
            .get_supported_types()
            .iter()
            .filter_map(|s| MediaType::parse(s))
            .collect();
        let check = config
            .get_check_command_line()
            .filter(|c| !c.is_empty())
            .map(|c| {
                let codes = config
                    .get_check_error_codes()
                    .filter(|c| !c.is_empty())
                    .map_or_else(|| vec![127], <[i32]>::to_vec);
                (c.to_vec(), codes)
            });
        ExternalParser {
            config,
            supported_types,
            check,
            check_result: OnceLock::new(),
        }
    }

    /// `getConfig()`.
    pub fn get_config(&self) -> &ExternalParserConfig {
        &self.config
    }

    fn is_available(&self) -> bool {
        let Some((cmd, codes)) = &self.check else {
            return true;
        };
        *self.check_result.get_or_init(|| {
            let cmd: Vec<&str> = cmd.iter().map(String::as_str).collect();
            process_utils::check_command(&cmd, codes)
        })
    }

    fn parse_isolated(
        &self,
        input: &IsolatedInput,
        tmp: &TemporaryResources,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let p = std::path::absolute(input.get_path())?;
        let mut out_file = None;
        let mut this_command_line = Vec::new();
        for c in self.config.get_command_line() {
            if c.contains(Self::INPUT_FILE_TOKEN) {
                // the argv is not a shell line: no escaping is wanted
                this_command_line.push(c.replace(Self::INPUT_FILE_TOKEN, &p.to_string_lossy()));
            } else if c.contains(Self::OUTPUT_FILE_TOKEN) {
                let out = std::path::absolute(tmp.create_temp_file("")?)?;
                this_command_line.push(c.replace(Self::OUTPUT_FILE_TOKEN, &out.to_string_lossy()));
                out_file = Some(out);
            } else {
                this_command_line.push(c.clone());
            }
        }
        let Some((program, args)) = this_command_line.split_first() else {
            // Java's ProcessBuilder.start fails on an empty command
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty command line").into());
        };
        let mut command = Command::new(program);
        command.args(args);
        // always capture both stdout and stderr in memory
        let result = process_utils::execute(
            &mut command,
            Some(context),
            self.config.get_timeout_millis(),
            self.config.get_max_std_out(),
            self.config.get_max_std_err(),
        )?;
        metadata.set_bool(&external_process::IS_TIMEOUT, result.is_timeout());
        metadata.set_int(&external_process::EXIT_VALUE, result.get_exit_value());
        ParseTimeout::checkpoint_context(Some(context));
        metadata.set_long(
            &external_process::STD_OUT_LENGTH,
            result.get_stdout_length(),
        );
        metadata.set_bool(
            &external_process::STD_OUT_IS_TRUNCATED,
            result.is_stdout_truncated(),
        );
        metadata.set_long(
            &external_process::STD_ERR_LENGTH,
            result.get_stderr_length(),
        );
        metadata.set_bool(
            &external_process::STD_ERR_IS_TRUNCATED,
            result.is_stderr_truncated(),
        );
        if self.config.is_return_stdout() {
            metadata.set(&external_process::STD_OUT, result.get_stdout());
        }
        if self.config.is_return_stderr() {
            metadata.set(&external_process::STD_ERR, result.get_stderr());
        }
        let has_output_file = out_file.is_some();
        let content_source = self
            .config
            .get_content_source()
            .unwrap_or(if has_output_file {
                "outputFile"
            } else {
                "stdout"
            });
        // the stream handlers write to `metadata` while the document is
        // open; the head is written from it as it is now (Java reads the
        // live metadata when the first body event arrives)
        let head = metadata.clone();
        let mut xhtml = XhtmlContentHandler::with_context(handler, &head, Some(context));
        xhtml.start_document()?;
        handle_stream(
            result.get_stdout(),
            self.config.get_stdout_handler(),
            content_source == "stdout",
            &mut xhtml,
            metadata,
            context,
        )?;
        handle_stream(
            result.get_stderr(),
            self.config.get_stderr_handler(),
            content_source == "stderr",
            &mut xhtml,
            metadata,
            context,
        )?;
        if let Some(out_file) = &out_file {
            handle_output_file(
                out_file,
                self.config.get_output_file_handler(),
                content_source == "outputFile",
                &mut xhtml,
                metadata,
                context,
            )?;
        }
        xhtml.end_document()?;
        Ok(())
    }
}

fn handle_stream(
    content: &str,
    handler: Option<&Arc<dyn Parser>>,
    is_content_source: bool,
    xhtml: &mut XhtmlContentHandler<'_, '_>,
    metadata: &mut Metadata,
    context: &mut ParseContext,
) -> Result<(), TikaError> {
    if content.is_empty() {
        return Ok(());
    }
    if let Some(handler) = handler {
        let mut tis = TikaInputStream::from_bytes(content.as_bytes().to_vec());
        if is_content_source {
            let mut body = BodyContentHandler::new(&mut *xhtml);
            handler.parse(&mut tis, &mut body, metadata, context)?;
        } else {
            handler.parse(&mut tis, &mut DefaultHandler, metadata, context)?;
        }
    } else if is_content_source {
        // no handler: the raw content, as XHTML text
        let lines: Vec<&str> = content.split('\n').collect();
        for (i, line) in lines.iter().enumerate() {
            xhtml.characters_str(*line)?;
            if i < lines.len() - 1 {
                xhtml.newline()?;
            }
        }
    }
    Ok(())
}

fn handle_output_file(
    out_file: &Path,
    handler: Option<&Arc<dyn Parser>>,
    is_content_source: bool,
    xhtml: &mut XhtmlContentHandler<'_, '_>,
    metadata: &mut Metadata,
    context: &mut ParseContext,
) -> Result<(), TikaError> {
    if let Some(handler) = handler {
        let mut tis = TikaInputStream::from_path(out_file)?;
        let result = if is_content_source {
            let mut body = BodyContentHandler::new(&mut *xhtml);
            handler.parse(&mut tis, &mut body, metadata, context)
        } else {
            handler.parse(&mut tis, &mut DefaultHandler, metadata, context)
        };
        drop(tis);
        result?;
    } else if is_content_source {
        // no handler: the raw file, as XHTML text (Java's strict UTF-8
        // reader fails on malformed input)
        let text = String::from_utf8(std::fs::read(out_file)?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        for line in read_lines(&text) {
            xhtml.characters_str(line)?;
            xhtml.newline()?;
        }
    }
    Ok(())
}

impl Parser for ExternalParser {
    /// The configured types once the check command (run on the first call)
    /// passes; none when it fails.
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        if self.is_available() {
            self.supported_types.clone()
        } else {
            BTreeSet::new()
        }
    }

    /// The document is given to the program under a fixed name, in a
    /// directory of its own.
    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let tmp = TemporaryResources::new();
        let path = tis.get_path()?;
        let input = match self.config.get_input_file_extension() {
            None => IsolatedInput::of_metadata(&path, metadata, context)?,
            Some(extension) => IsolatedInput::with_extension(&path, extension, context)?,
        };
        let result = self.parse_isolated(&input, &tmp, handler, metadata, context);
        // try-with-resources: the input, then the temporary files
        drop(input);
        let closed = tmp.close();
        result?;
        Ok(closed?)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.external.ExternalParser"
    }
}
