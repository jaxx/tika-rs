// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.FileCommandDetector`.

use std::io;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, OnceLock};

use crate::detect::Detector;
use crate::io::TikaInputStream;
use crate::metadata::{Metadata, Property, external_process};
use crate::mime::{MediaType, OCTET_STREAM};
use crate::parser::ParseContext;
use crate::utils::process_utils;

/// `FILE_MIME`: the type `file --mime-type` printed.
pub static FILE_MIME: LazyLock<Property> = LazyLock::new(|| Property::external_text("file:mime"));

const DEFAULT_TIMEOUT_MILLIS: i64 = 6000;
const DEFAULT_FILE_COMMAND_PATH: &str = "file";

/// `HAS_WARNED`: the missing-command warning is logged once per process.
static HAS_WARNED: AtomicBool = AtomicBool::new(false);

/// `FileCommandDetector`: runs the `file` command (`file -b --mime-type`)
/// on the stream's file, spooling it to disk if it has none. The answer is
/// stored as [`FILE_MIME`]; it is the detected type only with
/// [`set_use_mime`](Self::set_use_mime), else the detector answers
/// `application/octet-stream` and leaves the choice to the others.
#[derive(Debug)]
pub struct FileCommandDetector {
    /// `hasFileCommand`, checked on the first detection
    has_file_command: OnceLock<bool>,
    file_command_path: String,
    max_bytes: i32,
    timeout_millis: i64,
    use_mime: bool,
}

impl Default for FileCommandDetector {
    fn default() -> Self {
        FileCommandDetector {
            has_file_command: OnceLock::new(),
            file_command_path: DEFAULT_FILE_COMMAND_PATH.to_string(),
            max_bytes: 1_000_000,
            timeout_millis: DEFAULT_TIMEOUT_MILLIS,
            use_mime: false,
        }
    }
}

impl FileCommandDetector {
    /// `new FileCommandDetector()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `checkHasFile()`: whether `file -v` runs.
    pub fn check_has_file() -> bool {
        Self::check_has_file_at(DEFAULT_FILE_COMMAND_PATH)
    }

    /// `checkHasFile(fileCommandPath)`.
    pub fn check_has_file_at(file_command_path: &str) -> bool {
        process_utils::check_command(&[file_command_path, "-v"], &[])
    }

    /// `setFilePath`: the `file` command to run. Never let an untrusted
    /// user set this.
    pub fn set_file_path(&mut self, file_command_path: impl Into<String>) {
        self.file_command_path = file_command_path.into();
        // Java checks here too and drops the answer; the cached one is
        // for the old path
        self.has_file_command = OnceLock::new();
        Self::check_has_file_at(&self.file_command_path);
    }

    /// `setUseMime`
    pub fn set_use_mime(&mut self, use_mime: bool) {
        self.use_mime = use_mime;
    }

    /// `isUseMime`
    pub fn is_use_mime(&self) -> bool {
        self.use_mime
    }

    /// `setMaxBytes`: kept for configuration; Java never reads it either
    /// (the stream is always spooled whole).
    pub fn set_max_bytes(&mut self, max_bytes: i32) {
        self.max_bytes = max_bytes;
    }

    /// `setTimeoutMillis`
    pub fn set_timeout_millis(&mut self, timeout_millis: i64) {
        self.timeout_millis = timeout_millis;
    }

    /// `getTimeoutMillis`
    pub fn get_timeout_millis(&self) -> i64 {
        self.timeout_millis
    }

    /// `detectOnPath`
    fn detect_on_path(
        &self,
        path: &std::path::Path,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<MediaType> {
        let path = std::path::absolute(path)?;
        let mut command = Command::new(&self.file_command_path);
        // the argv is not a shell line: no escaping (Java quotes arguments
        // with spaces, which the process then sees)
        command.args(["-b", "--mime-type"]).arg(&path);
        // the clock is shared with the caller's context when it has one
        let mut context = context.clone();
        let result = process_utils::execute(
            &mut command,
            Some(&mut context),
            self.timeout_millis,
            10000,
            10000,
        )?;
        metadata.set_bool(&external_process::IS_TIMEOUT, result.is_timeout());
        if result.is_timeout() {
            return Ok(OCTET_STREAM.clone());
        }
        if result.get_exit_value() != 0 {
            metadata.set_int(&external_process::EXIT_VALUE, result.get_exit_value());
            return Ok(OCTET_STREAM.clone());
        }
        let mime = result.get_stdout();
        if crate::utils::string_utils::is_blank(Some(mime)) {
            return Ok(OCTET_STREAM.clone());
        }
        metadata.set(&FILE_MIME, mime);
        if self.use_mime {
            return Ok(MediaType::parse(mime).unwrap_or_else(|| OCTET_STREAM.clone()));
        }
        Ok(OCTET_STREAM.clone())
    }
}

impl Detector for FileCommandDetector {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<MediaType> {
        let has_file = *self
            .has_file_command
            .get_or_init(|| Self::check_has_file_at(&self.file_command_path));
        if !has_file {
            if !HAS_WARNED.swap(true, Ordering::Relaxed) {
                log::warn!("'file' command isn't working: '{}'", self.file_command_path);
            }
            return Ok(OCTET_STREAM.clone());
        }
        let Some(tis) = tis else {
            return Ok(OCTET_STREAM.clone());
        };
        // spool the full file to disk, if there is no underlying file
        let path = tis.get_path()?;
        self.detect_on_path(&path, metadata, context)
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.detect.FileCommandDetector"
    }
}
