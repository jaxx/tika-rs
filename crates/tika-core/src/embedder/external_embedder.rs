// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.embedder.ExternalEmbedder`.

use std::collections::BTreeSet;
use std::io::{self, Read, Write};
use std::process::{Command, Stdio};

use crate::embedder::Embedder;
use crate::error::TikaError;
use crate::io::{IsolatedInput, TemporaryResources, TikaInputStream};
use crate::metadata::{Metadata, Property};
use crate::mime::MediaType;
use crate::parser::ParseContext;
use crate::utils::process_utils;

/// `ExternalEmbedder`: embeds metadata with an external program (`sed`,
/// `exiftool`, ...). The document goes to the program's stdin, or as a
/// file in place of [`INPUT_FILE_TOKEN`](Self::INPUT_FILE_TOKEN); the
/// result comes from its stdout, or from the file in place of
/// [`OUTPUT_FILE_TOKEN`](Self::OUTPUT_FILE_TOKEN). The metadata becomes
/// `<argument><operator><value>` arguments, per
/// [`set_metadata_command_arguments`](Self::set_metadata_command_arguments).
/// The metadata command arguments: each property with its command line
/// parameters (Java: `Map<Property, String[]>`).
pub type MetadataCommandArguments = Vec<(Property, Option<Vec<String>>)>;

#[derive(Debug, Clone)]
pub struct ExternalEmbedder {
    supported_embed_types: BTreeSet<MediaType>,
    metadata_command_arguments: Option<MetadataCommandArguments>,
    command: Vec<String>,
    command_assignment_operator: String,
    command_assignment_delimeter: String,
    command_append_operator: String,
    quote_assignment_values: bool,
}

impl Default for ExternalEmbedder {
    fn default() -> Self {
        Self::new()
    }
}

/// Java `Runtime.exec(String)`: the command split on whitespace
/// (`StringTokenizer`'s ` \t\n\r\f`).
fn tokenize(command: &str) -> Vec<String> {
    command
        .split([' ', '\t', '\n', '\r', '\u{c}'])
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// The command `Runtime.exec` runs: a one-element command is a command
/// line, split on whitespace. Panics on an empty one (Java's
/// `IllegalArgumentException: Empty command`).
fn exec_command(cmd: &[String]) -> Command {
    let argv = if cmd.len() == 1 {
        tokenize(&cmd[0])
    } else {
        cmd.to_vec()
    };
    let Some((program, args)) = argv.split_first() else {
        panic!("Empty command");
    };
    let mut command = Command::new(program);
    command.args(args);
    command
}

/// Java `List.toString()` / `Arrays.toString`: `[a, b]`.
fn list_to_string(list: &[String]) -> String {
    format!("[{}]", list.join(", "))
}

impl ExternalEmbedder {
    /// `INPUT_FILE_TOKEN`.
    pub const INPUT_FILE_TOKEN: &'static str = "${INPUT}";
    /// `OUTPUT_FILE_TOKEN`.
    pub const OUTPUT_FILE_TOKEN: &'static str = "${OUTPUT}";
    /// `METADATA_COMMAND_ARGUMENTS_TOKEN`: replaced by the metadata
    /// arguments, one argument each.
    pub const METADATA_COMMAND_ARGUMENTS_TOKEN: &'static str = "${METADATA}";
    /// `METADATA_COMMAND_ARGUMENTS_SERIALIZED_TOKEN`: replaced, inside an
    /// argument, by the metadata arguments as one string, `[a, b]`.
    pub const METADATA_COMMAND_ARGUMENTS_SERIALIZED_TOKEN: &'static str = "${METADATA_SERIALIZED}";

    /// `new ExternalEmbedder()`: `sed` appending the serialized metadata
    /// to the input file; no metadata arguments, no types.
    pub fn new() -> Self {
        ExternalEmbedder {
            supported_embed_types: BTreeSet::new(),
            metadata_command_arguments: None,
            command: vec![
                "sed".to_string(),
                "-e".to_string(),
                format!(
                    "$a\\\n{}",
                    Self::METADATA_COMMAND_ARGUMENTS_SERIALIZED_TOKEN
                ),
                Self::INPUT_FILE_TOKEN.to_string(),
            ],
            command_assignment_operator: "=".to_string(),
            command_assignment_delimeter: ", ".to_string(),
            command_append_operator: "=".to_string(),
            quote_assignment_values: false,
        }
    }

    /// `serializeMetadata(arguments)`: `[a, b]`; empty for `None`.
    pub fn serialize_metadata(metadata_command_arguments: Option<&[String]>) -> String {
        metadata_command_arguments.map_or_else(String::new, list_to_string)
    }

    /// `check(checkCmd, errorValue...)`: whether the command runs and
    /// ends with none of the error values (127 when none are given). A
    /// one-element command is a command line, split on whitespace (Java
    /// `Runtime.exec(String)`); it is waited for without a timeout.
    /// Panics on an empty command, as Java.
    pub fn check(check_cmd: &[&str], error_value: &[i32]) -> bool {
        let error_value: &[i32] = if error_value.is_empty() {
            &[127]
        } else {
            error_value
        };
        let cmd: Vec<String> = check_cmd.iter().map(|s| s.to_string()).collect();
        let mut command = exec_command(&cmd);
        // Java leaves the pipes unread; nothing here reads them either
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match command.status() {
            Ok(status) => !error_value.contains(&process_utils::exit_value(status)),
            Err(_) => false,
        }
    }

    /// `getSupportedEmbedTypes()`.
    pub fn get_supported_embed_types_all(&self) -> &BTreeSet<MediaType> {
        &self.supported_embed_types
    }

    pub fn set_supported_embed_types(&mut self, types: impl IntoIterator<Item = MediaType>) {
        self.supported_embed_types = types.into_iter().collect();
    }

    /// `getCommand()`.
    pub fn get_command(&self) -> &[String] {
        &self.command
    }

    /// `setCommand(command...)`.
    pub fn set_command<S: Into<String>>(&mut self, command: impl IntoIterator<Item = S>) {
        self.command = command.into_iter().map(Into::into).collect();
    }

    pub fn get_command_assignment_operator(&self) -> &str {
        &self.command_assignment_operator
    }

    pub fn set_command_assignment_operator(&mut self, operator: &str) {
        self.command_assignment_operator = operator.to_string();
    }

    /// `getCommandAssignmentDelimeter()` (Java's spelling). Not used when
    /// embedding, as in Java.
    pub fn get_command_assignment_delimeter(&self) -> &str {
        &self.command_assignment_delimeter
    }

    pub fn set_command_assignment_delimeter(&mut self, delimeter: &str) {
        self.command_assignment_delimeter = delimeter.to_string();
    }

    pub fn get_command_append_operator(&self) -> &str {
        &self.command_append_operator
    }

    pub fn set_command_append_operator(&mut self, operator: &str) {
        self.command_append_operator = operator.to_string();
    }

    pub fn is_quote_assignment_values(&self) -> bool {
        self.quote_assignment_values
    }

    pub fn set_quote_assignment_values(&mut self, quote: bool) {
        self.quote_assignment_values = quote;
    }

    /// `getMetadataCommandArguments()`: each property with its command
    /// line parameters, in the order set (Java: a `HashMap`).
    pub fn get_metadata_command_arguments(&self) -> Option<&MetadataCommandArguments> {
        self.metadata_command_arguments.as_ref()
    }

    /// `setMetadataCommandArguments(arguments)`; `None` turns metadata
    /// embedding off.
    pub fn set_metadata_command_arguments(&mut self, arguments: Option<MetadataCommandArguments>) {
        self.metadata_command_arguments = arguments;
    }

    /// `getCommandMetadataSegments(metadata)`: for each metadata name
    /// with command line parameters, `<parameter><append operator><value>`
    /// per value of a multi-valued name, else
    /// `<parameter><assignment operator><value>`; values quoted in `'`
    /// when asked. Panics when no metadata arguments are set and the
    /// metadata has a name (Java's `NullPointerException`).
    pub fn get_command_metadata_segments(&self, metadata: &Metadata) -> Vec<String> {
        let mut segments = Vec::new();
        let quote = |v: &str| {
            if self.quote_assignment_values {
                format!("'{v}'")
            } else {
                v.to_string()
            }
        };
        for name in metadata.names() {
            let arguments = self.metadata_command_arguments.as_ref().expect(
                "Cannot invoke \"java.util.Map.keySet()\": the metadata command arguments are null",
            );
            for (property, parameters) in arguments {
                if name != property.name() {
                    continue;
                }
                let Some(parameters) = parameters else {
                    continue;
                };
                for parameter in parameters {
                    if metadata.is_multi_valued(name) {
                        for value in metadata.get_values(name) {
                            segments.push(format!(
                                "{parameter}{}{}",
                                self.command_append_operator,
                                quote(value)
                            ));
                        }
                    } else {
                        // Java: a missing value is "null"
                        let value = metadata.get(name).unwrap_or("null");
                        segments.push(format!(
                            "{parameter}{}{}",
                            self.command_assignment_operator,
                            quote(value)
                        ));
                    }
                }
            }
        }
        segments
    }

    /// The command line for `metadata`, and where the input and output
    /// go.
    fn build_command(
        &self,
        metadata: &Metadata,
        tis: &mut TikaInputStream,
        tmp: &TemporaryResources,
        context: &ParseContext,
    ) -> io::Result<Built> {
        let has_metadata_command_arguments = self
            .metadata_command_arguments
            .as_ref()
            .is_some_and(|a| !a.is_empty());
        let segments = if has_metadata_command_arguments {
            Some(self.get_command_metadata_segments(metadata))
        } else {
            None
        };
        let mut built = Built {
            cmd: Vec::new(),
            isolated: None,
            output_file: None,
        };
        let mut serialize_token = false;
        let mut replaced_token = false;
        for segment in &self.command {
            let mut segment = segment.clone();
            if segment.contains(Self::INPUT_FILE_TOKEN) {
                if built.isolated.is_none() {
                    built.isolated = Some(IsolatedInput::of_metadata(
                        &tis.get_path()?,
                        metadata,
                        context,
                    )?);
                }
                let path = built.isolated.as_ref().expect("isolated").get_path();
                segment = segment.replace(Self::INPUT_FILE_TOKEN, &path.to_string_lossy());
            }
            if segment.contains(Self::OUTPUT_FILE_TOKEN) {
                let file = tmp.create_temp_file("")?;
                segment = segment.replace(Self::OUTPUT_FILE_TOKEN, &file.to_string_lossy());
                built.output_file = Some(file);
            }
            if segment.contains(Self::METADATA_COMMAND_ARGUMENTS_SERIALIZED_TOKEN) {
                serialize_token = true;
            }
            if segment.contains(Self::METADATA_COMMAND_ARGUMENTS_TOKEN) {
                if let Some(segments) = &segments {
                    built.cmd.extend(segments.iter().cloned());
                }
                replaced_token = true;
            } else {
                built.cmd.push(segment);
            }
        }
        if let Some(segments) = &segments {
            if serialize_token {
                let serialized = Self::serialize_metadata(Some(segments));
                for segment in &mut built.cmd {
                    if segment.contains(Self::METADATA_COMMAND_ARGUMENTS_SERIALIZED_TOKEN) {
                        *segment = segment.replace(
                            Self::METADATA_COMMAND_ARGUMENTS_SERIALIZED_TOKEN,
                            &serialized,
                        );
                    }
                }
            } else if !replaced_token {
                // tack the metadata onto the end of the command
                built.cmd.extend(segments.iter().cloned());
            }
        }
        // with no metadata arguments a serialized token stays as it is
        Ok(built)
    }
}

/// A command line ready to run.
struct Built {
    cmd: Vec<String>,
    /// the document as a file, when the command names it
    isolated: Option<IsolatedInput>,
    /// where the program writes its output, when the command names it
    output_file: Option<std::path::PathBuf>,
}

impl Embedder for ExternalEmbedder {
    fn get_supported_embed_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        self.supported_embed_types.clone()
    }

    /// Runs the command and writes its output to `out`; fails with the
    /// command and its stderr when it exits with anything but 0.
    fn embed(
        &self,
        metadata: &mut Metadata,
        tis: &mut TikaInputStream,
        out: &mut dyn Write,
        context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let tmp = TemporaryResources::new();
        let result = self.run(metadata, tis, out, context, &tmp);
        let closed = tmp.close();
        result?;
        Ok(closed?)
    }
}

impl ExternalEmbedder {
    fn run(
        &self,
        metadata: &Metadata,
        tis: &mut TikaInputStream,
        out: &mut dyn Write,
        context: &ParseContext,
        tmp: &TemporaryResources,
    ) -> Result<(), TikaError> {
        let built = self.build_command(metadata, tis, tmp, context)?;
        let input_to_stdin = built.isolated.is_none();
        let mut command = exec_command(&built.cmd);
        // with an output file Java never reads stdout, so a program that
        // fills the pipe blocks; here that stdout is discarded
        let stdout_to = if built.output_file.is_none() {
            Stdio::piped()
        } else {
            Stdio::null()
        };
        command
            .stdin(Stdio::piped())
            .stdout(stdout_to)
            .stderr(Stdio::piped());
        let mut child = command.spawn()?;
        let mut stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let mut stderr = child.stderr.take().expect("piped");
        let (status, stderr_bytes) = std::thread::scope(|scope| -> io::Result<_> {
            let err = scope.spawn(move || {
                let mut buf = Vec::new();
                // Java prints a copy failure and goes on
                if let Err(e) = stderr.read_to_end(&mut buf) {
                    log::warn!("ERROR: {e}");
                }
                buf
            });
            if input_to_stdin {
                let mut stdin = stdin.take().expect("piped");
                let input: &mut TikaInputStream = tis;
                scope.spawn(move || {
                    if let Err(e) = io::copy(input, &mut stdin) {
                        log::warn!("ERROR: {e}");
                    }
                    // the end of the input (Java leaves stdin open, so a
                    // program reading it to its end never ends)
                    drop(stdin);
                });
            } else {
                // not writing to stdin: close it
                drop(stdin.take());
            }
            if let Some(mut stdout) = stdout
                && let Err(e) = io::copy(&mut stdout, out)
            {
                log::warn!("ERROR: {e}");
            }
            let status = child.wait()?;
            if let Some(file) = &built.output_file {
                // the program is done: its output file is the result
                let mut output = std::fs::File::open(file)?;
                io::copy(&mut output, out)?;
            }
            Ok((status, err.join().unwrap_or_default()))
        })?;
        drop(built.isolated);
        // Java closes the caller's output stream; a `Write` is flushed
        let _ = out.flush();
        if process_utils::exit_value(status) != 0 {
            return Err(TikaError::tika(format!(
                "There was an error executing the command line\nExecutable Command:\n\n{}\nExecutable Error:\n\n{}",
                list_to_string(&built.cmd),
                crate::java::lang::new_string_utf8(&stderr_bytes)
            )));
        }
        Ok(())
    }
}
