// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.strings.StringsParser`.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use tika_core::config::ParseTimeout;
use tika_core::detect::{Detector, FileCommandDetector};
use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::java::io::{InputStreamReader, Reader};
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::{Metadata, http_headers};
use tika_core::mime::{MediaType, OCTET_STREAM};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::{ContentHandler, XhtmlContentHandler};
use tika_core::utils::{process_utils, system_utils};

use super::StringsConfig;

/// `StringsParser`: the printable strings of any bytes
/// (`application/octet-stream`), found by the GNU `strings` command; the
/// `file` command is run as Java does. Not registered (`spi = false`).
/// Call [`initialize`](Self::initialize) before parsing: until then (and
/// if `strings` does not run) parsing writes nothing.
#[derive(Debug)]
pub struct StringsParser {
    default_config: StringsConfig,
    file_command_detector: Option<FileCommandDetector>,
    strings_present: bool,
    /// whether the strings program takes `-e`
    has_encoding_option: bool,
}

impl Default for StringsParser {
    fn default() -> Self {
        Self::with_config(StringsConfig::new())
    }
}

impl StringsParser {
    /// `new StringsParser()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `new StringsParser(config)`.
    pub fn with_config(config: StringsConfig) -> Self {
        StringsParser {
            default_config: config,
            file_command_detector: None,
            strings_present: false,
            has_encoding_option: false,
        }
    }

    /// `getStringsProg()`: `strings.exe` on Windows, else `strings`.
    pub fn get_strings_prog() -> &'static str {
        if *system_utils::IS_OS_WINDOWS {
            "strings.exe"
        } else {
            "strings"
        }
    }

    /// `getDefaultConfig`
    pub fn get_default_config(&self) -> &StringsConfig {
        &self.default_config
    }

    /// `initialize()` (`Initializable`): checks for `strings` (and its
    /// `-e`), and sets up the `file` detector.
    pub fn initialize(&mut self) {
        self.check_for_strings();
        let mut detector = FileCommandDetector::new();
        detector.set_file_path(self.default_config.get_file_path());
        detector.set_timeout_millis(self.default_config.get_timeout_millis());
        self.file_command_detector = Some(detector);
    }

    fn strings_prog(&self) -> String {
        format!(
            "{}{}",
            self.default_config.get_strings_path(),
            Self::get_strings_prog()
        )
    }

    /// `checkForStrings`
    fn check_for_strings(&mut self) {
        let prog = self.strings_prog();
        self.strings_present = process_utils::check_command(&[&prog, "--version"], &[]);
        if !self.strings_present {
            return;
        }
        if !*system_utils::IS_OS_WINDOWS {
            let encoding = self.default_config.get_encoding().get().to_string();
            // exit status 1: general error; 2: incorrect usage
            self.has_encoding_option =
                process_utils::check_command(&[&prog, "-e", &encoding, "/dev/null"], &[1, 2]);
        }
    }

    /// `doFile`: Java keeps the `Content-Type` the `file` detector leaves,
    /// which it never sets, so this is always `None`.
    fn do_file(&self, tis: &mut TikaInputStream) -> Result<Option<String>, TikaError> {
        let mut tmp = Metadata::new();
        if let Some(d) = &self.file_command_detector {
            d.detect(Some(tis), &mut tmp, &ParseContext::new())?;
        }
        Ok(tmp.get(&*http_headers::CONTENT_TYPE).map(str::to_string))
    }

    /// `doStrings`: runs `strings` on the file and writes what it prints;
    /// the number of chars read.
    fn do_strings(
        &self,
        input: &Path,
        config: &StringsConfig,
        xhtml: &mut XhtmlContentHandler<'_, '_>,
        context: &mut ParseContext,
    ) -> Result<usize, TikaError> {
        let mut command = Command::new(self.strings_prog());
        command.arg("-n").arg(config.get_min_length().to_string());
        // the encoding option is not supported by Windows (and other)
        // versions
        if self.has_encoding_option {
            command
                .arg("-e")
                .arg(config.get_encoding().get().to_string());
        }
        command
            .arg(input)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command.spawn()?;
        let stdout = child.stdout.take();
        // Java's gobbler thread writes to the handler as it reads; the
        // handler stays on this thread here, so the text is gathered and
        // written once the process is done
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(out) = stdout
                && let Some(mut reader) =
                    InputStreamReader::new(out, Charset::for_name("UTF-8").unwrap())
            {
                // read errors end the text, as Java swallows them
                while matches!(reader.read_chars(&mut text, 1024), Ok(n) if n > 0) {}
            }
            let _ = tx.send(text);
        });
        let requested = config.get_timeout_millis();
        let waited = (|| {
            let timeout = ParseTimeout::get_or_create(Some(context)).budget_for(requested);
            let completed =
                process_utils::wait_for_with_heartbeat(&mut child, Some(context), timeout)?;
            if !completed {
                return Err(TikaError::timeout_with(
                    "strings process timed out",
                    requested,
                    timeout,
                ));
            }
            let text = rx
                .recv_timeout(Duration::from_millis(10000))
                .unwrap_or_default();
            ParseTimeout::checkpoint_context(Some(context));
            Ok(text)
        })();
        // Java's finally
        let _ = child.kill();
        let _ = child.wait();
        let text = waited?;
        xhtml.characters_str(text.as_str())?;
        Ok(text.encode_utf16().count())
    }
}

impl Parser for StringsParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        [OCTET_STREAM.clone()].into_iter().collect()
    }

    fn parse(
        &self,
        tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        if !self.strings_present {
            return Ok(());
        }
        let config = context
            .get::<StringsConfig>()
            .cloned()
            .unwrap_or_else(|| self.default_config.clone());
        let input = tis.get_file()?;
        metadata.set_str(
            "strings:min-len",
            config.get_min_length().to_string().as_str(),
        );
        // Java's StringsConfig has no toString: Object's, class name and
        // identity hash
        let identity = format!(
            "org.apache.tika.parser.strings.StringsConfig@{:x}",
            (&raw const config as usize) as u32
        );
        metadata.set_str("strings:encoding", identity.as_str());
        let file_output = self.do_file(tis)?;
        metadata.set_str("strings:file_output", file_output.as_deref());
        let total = {
            let mut xhtml = XhtmlContentHandler::with_context(handler, metadata, Some(context));
            xhtml.start_document()?;
            let total = self.do_strings(&input, &config, &mut xhtml, context)?;
            xhtml.end_document()?;
            total
        };
        metadata.set_str("strings:length", total.to_string().as_str());
        Ok(())
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.parser.strings.StringsParser"
    }
}
