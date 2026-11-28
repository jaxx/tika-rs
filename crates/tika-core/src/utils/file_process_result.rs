// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.FileProcessResult`.

use std::fmt;

/// `FileProcessResult`: what an external process left behind. Lengths
/// count UTF-16 units (Java `String.length()`), except a redirected
/// stdout's, which is its file size in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileProcessResult {
    pub(crate) stderr: String,
    pub(crate) stdout: String,
    pub(crate) exit_value: i32,
    pub(crate) process_time_millis: i64,
    pub(crate) is_timeout: bool,
    pub(crate) stdout_length: i64,
    pub(crate) stderr_length: i64,
    pub(crate) stderr_truncated: bool,
    pub(crate) stdout_truncated: bool,
    pub(crate) requested_timeout_millis: i64,
    pub(crate) granted_timeout_millis: i64,
}

impl Default for FileProcessResult {
    fn default() -> Self {
        FileProcessResult {
            stderr: String::new(),
            stdout: String::new(),
            exit_value: -1,
            process_time_millis: -1,
            is_timeout: false,
            stdout_length: -1,
            stderr_length: -1,
            stderr_truncated: false,
            stdout_truncated: false,
            requested_timeout_millis: -1,
            granted_timeout_millis: -1,
        }
    }
}

impl FileProcessResult {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_stderr(&self) -> &str {
        &self.stderr
    }

    pub fn get_stdout(&self) -> &str {
        &self.stdout
    }

    pub fn get_exit_value(&self) -> i32 {
        self.exit_value
    }

    pub fn get_process_time_millis(&self) -> i64 {
        self.process_time_millis
    }

    pub fn is_timeout(&self) -> bool {
        self.is_timeout
    }

    pub fn get_stdout_length(&self) -> i64 {
        self.stdout_length
    }

    pub fn get_stderr_length(&self) -> i64 {
        self.stderr_length
    }

    pub fn is_stderr_truncated(&self) -> bool {
        self.stderr_truncated
    }

    pub fn is_stdout_truncated(&self) -> bool {
        self.stdout_truncated
    }

    pub fn set_stderr(&mut self, stderr: impl Into<String>) {
        self.stderr = stderr.into();
    }

    pub fn set_stdout(&mut self, stdout: impl Into<String>) {
        self.stdout = stdout.into();
    }

    pub fn set_exit_value(&mut self, exit_value: i32) {
        self.exit_value = exit_value;
    }

    pub fn set_process_time_millis(&mut self, millis: i64) {
        self.process_time_millis = millis;
    }

    pub fn set_timeout(&mut self, timeout: bool) {
        self.is_timeout = timeout;
    }

    pub fn set_stdout_length(&mut self, length: i64) {
        self.stdout_length = length;
    }

    pub fn set_stderr_length(&mut self, length: i64) {
        self.stderr_length = length;
    }

    pub fn set_stderr_truncated(&mut self, truncated: bool) {
        self.stderr_truncated = truncated;
    }

    pub fn set_stdout_truncated(&mut self, truncated: bool) {
        self.stdout_truncated = truncated;
    }

    pub fn get_requested_timeout_millis(&self) -> i64 {
        self.requested_timeout_millis
    }

    pub fn set_requested_timeout_millis(&mut self, millis: i64) {
        self.requested_timeout_millis = millis;
    }

    pub fn get_granted_timeout_millis(&self) -> i64 {
        self.granted_timeout_millis
    }

    pub fn set_granted_timeout_millis(&mut self, millis: i64) {
        self.granted_timeout_millis = millis;
    }

    /// `isClippedByRemaining()`: the task's time left granted less than
    /// was asked for.
    pub fn is_clipped_by_remaining(&self) -> bool {
        self.requested_timeout_millis >= 0
            && self.granted_timeout_millis >= 0
            && self.granted_timeout_millis < self.requested_timeout_millis
    }
}

impl fmt::Display for FileProcessResult {
    /// Java's `toString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "FileProcessResult{{stderr='{}', stdout='{}', exitValue={}, processTimeMillis={}, \
             isTimeout={}, stdoutLength={}, stderrLength={}, stderrTruncated={}, \
             stdoutTruncated={}, requestedTimeoutMillis={}, grantedTimeoutMillis={}}}",
            self.stderr,
            self.stdout,
            self.exit_value,
            self.process_time_millis,
            self.is_timeout,
            self.stdout_length,
            self.stderr_length,
            self.stderr_truncated,
            self.stdout_truncated,
            self.requested_timeout_millis,
            self.granted_timeout_millis
        )
    }
}
