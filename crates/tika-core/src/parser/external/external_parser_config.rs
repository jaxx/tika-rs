// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.external.ExternalParserConfig`.

use std::fmt;
use std::sync::Arc;

use crate::parser::Parser;
use crate::parser::external::ExternalParser;

/// `ExternalParserConfig`: what an [`ExternalParser`] runs and how it reads
/// the result. Fixed once the parser is built: the parser takes no
/// per-request config, for security.
#[derive(Clone)]
pub struct ExternalParserConfig {
    supported_types: Vec<String>,
    command_line: Vec<String>,
    stdout_handler: Option<Arc<dyn Parser>>,
    stderr_handler: Option<Arc<dyn Parser>>,
    output_file_handler: Option<Arc<dyn Parser>>,
    content_source: Option<String>,
    check_command_line: Option<Vec<String>>,
    check_error_codes: Option<Vec<i32>>,
    return_stdout: bool,
    return_stderr: bool,
    timeout_millis: i64,
    max_std_err: i32,
    max_std_out: i32,
    input_file_extension: Option<String>,
}

impl Default for ExternalParserConfig {
    fn default() -> Self {
        ExternalParserConfig {
            supported_types: Vec::new(),
            command_line: Vec::new(),
            stdout_handler: None,
            stderr_handler: None,
            output_file_handler: None,
            content_source: None,
            check_command_line: None,
            check_error_codes: None,
            return_stdout: false,
            return_stderr: false,
            timeout_millis: ExternalParser::DEFAULT_TIMEOUT_MILLIS,
            max_std_err: 10000,
            max_std_out: 10000,
            input_file_extension: None,
        }
    }
}

impl fmt::Debug for ExternalParserConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = |p: &Option<Arc<dyn Parser>>| p.as_ref().map(|p| p.class_name());
        f.debug_struct("ExternalParserConfig")
            .field("supported_types", &self.supported_types)
            .field("command_line", &self.command_line)
            .field("stdout_handler", &name(&self.stdout_handler))
            .field("stderr_handler", &name(&self.stderr_handler))
            .field("output_file_handler", &name(&self.output_file_handler))
            .field("content_source", &self.content_source)
            .field("check_command_line", &self.check_command_line)
            .field("check_error_codes", &self.check_error_codes)
            .field("return_stdout", &self.return_stdout)
            .field("return_stderr", &self.return_stderr)
            .field("timeout_millis", &self.timeout_millis)
            .field("max_std_err", &self.max_std_err)
            .field("max_std_out", &self.max_std_out)
            .field("input_file_extension", &self.input_file_extension)
            .finish()
    }
}

/// Java's `matches("(\\.[A-Za-z0-9]{1,16})?")`.
fn is_extension(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('.') else {
        return s.is_empty();
    };
    (1..=16).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_alphanumeric())
}

impl ExternalParserConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_supported_types(&self) -> &[String] {
        &self.supported_types
    }

    pub fn set_supported_types<S: Into<String>>(&mut self, types: impl IntoIterator<Item = S>) {
        self.supported_types = types.into_iter().map(Into::into).collect();
    }

    pub fn get_command_line(&self) -> &[String] {
        &self.command_line
    }

    pub fn set_command_line<S: Into<String>>(&mut self, command_line: impl IntoIterator<Item = S>) {
        self.command_line = command_line.into_iter().map(Into::into).collect();
    }

    pub fn get_stdout_handler(&self) -> Option<&Arc<dyn Parser>> {
        self.stdout_handler.as_ref()
    }

    pub fn set_stdout_handler(&mut self, handler: Option<Arc<dyn Parser>>) {
        self.stdout_handler = handler;
    }

    pub fn get_stderr_handler(&self) -> Option<&Arc<dyn Parser>> {
        self.stderr_handler.as_ref()
    }

    pub fn set_stderr_handler(&mut self, handler: Option<Arc<dyn Parser>>) {
        self.stderr_handler = handler;
    }

    pub fn get_output_file_handler(&self) -> Option<&Arc<dyn Parser>> {
        self.output_file_handler.as_ref()
    }

    pub fn set_output_file_handler(&mut self, handler: Option<Arc<dyn Parser>>) {
        self.output_file_handler = handler;
    }

    /// `getContentSource()`: which stream gives the XHTML content:
    /// `"stdout"`, `"stderr"`, `"outputFile"` or `"none"`. Unset, it is
    /// `"outputFile"` when the command line names `${OUTPUT_FILE}`, else
    /// `"stdout"`.
    pub fn get_content_source(&self) -> Option<&str> {
        self.content_source.as_deref()
    }

    pub fn set_content_source(&mut self, content_source: Option<&str>) {
        self.content_source = content_source.map(str::to_string);
    }

    pub fn get_check_command_line(&self) -> Option<&[String]> {
        self.check_command_line.as_deref()
    }

    pub fn set_check_command_line<S: Into<String>>(
        &mut self,
        check_command_line: Option<impl IntoIterator<Item = S>>,
    ) {
        self.check_command_line =
            check_command_line.map(|c| c.into_iter().map(Into::into).collect());
    }

    pub fn get_check_error_codes(&self) -> Option<&[i32]> {
        self.check_error_codes.as_deref()
    }

    pub fn set_check_error_codes(&mut self, codes: Option<Vec<i32>>) {
        self.check_error_codes = codes;
    }

    pub fn is_return_stdout(&self) -> bool {
        self.return_stdout
    }

    pub fn set_return_stdout(&mut self, return_stdout: bool) {
        self.return_stdout = return_stdout;
    }

    pub fn is_return_stderr(&self) -> bool {
        self.return_stderr
    }

    pub fn set_return_stderr(&mut self, return_stderr: bool) {
        self.return_stderr = return_stderr;
    }

    pub fn get_timeout_millis(&self) -> i64 {
        self.timeout_millis
    }

    pub fn set_timeout_millis(&mut self, timeout_millis: i64) {
        self.timeout_millis = timeout_millis;
    }

    pub fn get_max_std_err(&self) -> i32 {
        self.max_std_err
    }

    pub fn set_max_std_err(&mut self, max: i32) {
        self.max_std_err = max;
    }

    pub fn get_max_std_out(&self) -> i32 {
        self.max_std_out
    }

    pub fn set_max_std_out(&mut self, max: i32) {
        self.max_std_out = max;
    }

    pub fn get_input_file_extension(&self) -> Option<&str> {
        self.input_file_extension.as_deref()
    }

    /// `setInputFileExtension(ext)`: the program gets the document as a
    /// file named `input` in a directory of its own. By default the file
    /// keeps an extension of the detected type; this fixes one instead
    /// (`".wav"`), or none (`""`). Panics unless it is empty or a dot and
    /// 1-16 ASCII letters or digits (Java: `IllegalArgumentException`).
    pub fn set_input_file_extension(&mut self, extension: Option<&str>) {
        if let Some(e) = extension
            && !is_extension(e)
        {
            panic!("inputFileExtension must be empty or a dot and letters or digits");
        }
        self.input_file_extension = extension.map(str::to_string);
    }
}
