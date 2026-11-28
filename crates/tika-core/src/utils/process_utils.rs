// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.ProcessUtils`: runs external processes
//! under a timeout, captures their output, and makes sure nothing they
//! started outlives them.

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::config::ParseTimeout;
use crate::parser::ParseContext;
use crate::utils::file_process_result::FileProcessResult;
use crate::utils::stream_gobbler::StreamGobbler;
use crate::utils::system_utils;

/// `HEARTBEAT_INTERVAL_MILLIS`: how often a bounded wait checkpoints the
/// task's [`ParseTimeout`]; finer than any progress timeout, or a long wait
/// looks hung.
pub const HEARTBEAT_INTERVAL_MILLIS: i64 = 1000;

/// `DEFAULT_CHECK_COMMAND_TIMEOUT_MILLIS`: the wait for a
/// [`check_command`] probe such as `myapp --version`.
pub const DEFAULT_CHECK_COMMAND_TIMEOUT_MILLIS: i64 = 5000;

/// Java's `PROCESS_MAP`: the processes being waited on, by id, as pids.
static PROCESS_MAP: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(Mutex::default);
/// `AbstractExternalProcessParser`'s own `PROCESS_MAP`.
static PARSER_PROCESS_MAP: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(Mutex::default);
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// Registers a running process; the id is for [`release`].
fn new_id() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    )
}

pub(crate) fn register(child: &Child) -> String {
    let id = new_id();
    process_map().insert(id.clone(), child.id());
    id
}

/// `AbstractExternalProcessParser.register(process)`.
pub(crate) fn register_parser_process(child: &Child) -> String {
    let id = new_id();
    lock(&PARSER_PROCESS_MAP).insert(id.clone(), child.id());
    id
}

/// `AbstractExternalProcessParser.release(id)`.
pub(crate) fn release_parser_process(id: &str) -> Option<u32> {
    lock(&PARSER_PROCESS_MAP).remove(id)
}

/// Forgets a registered process; its pid if it was registered.
pub(crate) fn release(id: &str) -> Option<u32> {
    process_map().remove(id)
}

fn lock(map: &'static Mutex<HashMap<String, u32>>) -> MutexGuard<'static, HashMap<String, u32>> {
    map.lock().unwrap_or_else(|e| e.into_inner())
}

fn process_map() -> MutexGuard<'static, HashMap<String, u32>> {
    lock(&PROCESS_MAP)
}

/// Java's shutdown hook: forcibly destroys every process still registered
/// here (by [`execute`] or an
/// [`AbstractExternalProcessParser`](crate::parser::AbstractExternalProcessParser)),
/// with its descendants. Rust runs no hook at exit, so an application
/// calls this as it shuts down.
pub fn destroy_registered() {
    let pids: Vec<u32> = process_map().drain().map(|(_, pid)| pid).collect();
    // the parsers' processes are destroyed without their descendants, as Java
    let parser_pids: Vec<u32> = lock(&PARSER_PROCESS_MAP)
        .drain()
        .map(|(_, pid)| pid)
        .collect();
    if pids.is_empty() && parser_pids.is_empty() {
        return;
    }
    let Some(system) = processes() else {
        return;
    };
    for pid in pids {
        let pid = Pid::from_u32(pid);
        let descendants = descendants_of(&system, pid);
        kill(&system, pid);
        for d in descendants {
            kill(&system, d);
        }
    }
    for pid in parser_pids {
        kill(&system, Pid::from_u32(pid));
    }
}

/// A snapshot of the running processes, with their parents; `None` when
/// they cannot be listed.
fn processes() -> Option<System> {
    let mut system = System::new()
        .inspect_err(|e| log::debug!("cannot list processes: {e}"))
        .ok()?;
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    Some(system)
}

fn descendants_of(system: &System, root: Pid) -> Vec<Pid> {
    let mut children: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for (pid, process) in system.processes() {
        if let Some(parent) = process.parent() {
            children.entry(parent).or_default().push(*pid);
        }
    }
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(pid) = pending.pop() {
        for &child in children.get(&pid).into_iter().flatten() {
            if child != root && !found.contains(&child) {
                found.push(child);
                pending.push(child);
            }
        }
    }
    found
}

fn kill(system: &System, pid: Pid) {
    if let Some(process) = system.process(pid) {
        process.kill();
    }
}

fn is_alive(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(None))
}

/// `destroyForciblyWithDescendants(process)`: kills the process and the
/// descendants it has at the time of the call.
pub fn destroy_forcibly_with_descendants(child: &mut Child) {
    let descendants = list_descendants(child);
    if let Err(e) = child.kill() {
        log::debug!("could not kill process {}: {e}", child.id());
    }
    if descendants.is_empty() {
        return;
    }
    let Some(system) = processes() else {
        return;
    };
    for pid in descendants {
        kill(&system, pid);
    }
}

fn list_descendants(child: &mut Child) -> Vec<Pid> {
    if !is_alive(child) {
        return Vec::new();
    }
    let Some(system) = processes() else {
        log::debug!(
            "cannot list the descendants of {}; destroying only the process",
            child.id()
        );
        return Vec::new();
    };
    let descendants = descendants_of(&system, Pid::from_u32(child.id()));
    // the listing finds the parent by pid; a process that has ended since
    // may have had its pid reused
    if is_alive(child) {
        descendants
    } else {
        Vec::new()
    }
}

/// `escapeCommandLine(arg)`: on Windows, double-quotes an argument holding
/// a space that is not already quoted at either end.
pub fn escape_command_line(arg: Option<&str>) -> Option<String> {
    let arg = arg?;
    if arg.contains(' ')
        && *system_utils::IS_OS_WINDOWS
        && !arg.starts_with('"')
        && !arg.ends_with('"')
    {
        return Some(format!("\"{arg}\""));
    }
    Some(arg.to_string())
}

/// `unescapeCommandLine(arg)`: on Windows, strips the double quotes
/// around an argument holding a space.
pub fn unescape_command_line(arg: &str) -> String {
    if arg.contains(' ')
        && *system_utils::IS_OS_WINDOWS
        && arg.starts_with('"')
        && arg.ends_with('"')
    {
        // Java's substring(1, length - 1)
        return arg[1..arg.len() - 1].to_string();
    }
    arg.to_string()
}

/// Java's `exitValue()`: the code, or on Unix 128 plus the signal that
/// ended the process.
fn exit_value(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    -1
}

/// The granted timeout: what the context's [`ParseTimeout`] allows of the
/// request, or all of it with no context.
fn grant(context: Option<&mut ParseContext>, requested_timeout_millis: i64) -> i64 {
    match context {
        None => requested_timeout_millis,
        Some(c) => ParseTimeout::get_or_create(Some(c)).budget_for(requested_timeout_millis),
    }
}

/// `failFastIfNoGrantedTimeout`: a zero or negative grant is a timeout
/// without starting the process.
fn fail_fast_if_no_granted_timeout(
    requested_timeout_millis: i64,
    granted_timeout_millis: i64,
) -> Option<FileProcessResult> {
    (granted_timeout_millis <= 0).then(|| FileProcessResult {
        is_timeout: true,
        requested_timeout_millis,
        granted_timeout_millis,
        process_time_millis: 0,
        stdout_length: 0,
        stderr_length: 0,
        ..FileProcessResult::default()
    })
}

/// A started process: destroyed with its descendants and released however
/// [`execute`] leaves (Java's `finally`).
struct Started {
    child: Child,
    id: String,
}

impl Started {
    fn spawn(command: &mut Command) -> io::Result<Self> {
        let child = command.spawn()?;
        let id = register(&child);
        Ok(Started { child, id })
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        destroy_forcibly_with_descendants(&mut self.child);
        release(&self.id);
    }
}

/// Drains a stream on a thread of its own; the receiver hears when it is
/// done (Java's `Thread.join(millis)`).
fn gobble(gobbler: &StreamGobbler, stream: Option<impl io::Read + Send + 'static>) -> Receiver<()> {
    let (done, finished) = mpsc::channel();
    match stream {
        Some(stream) => {
            let gobbler = gobbler.clone();
            thread::spawn(move || {
                gobbler.run(stream);
                // the waiter may have stopped listening
                let _ = done.send(());
            });
        }
        None => {
            let _ = done.send(());
        }
    }
    finished
}

fn join(finished: &Receiver<()>, millis: u64) {
    let _ = finished.recv_timeout(Duration::from_millis(millis));
}

fn elapsed_millis(start: Instant) -> i64 {
    start.elapsed().as_millis() as i64
}

/// `execute(pb, context, requestedTimeoutMillis, maxStdoutBuffer,
/// maxStdErrBuffer)`: runs `command`, keeping up to the given number of
/// characters of stdout and stderr. The wait is bounded to what the
/// context's [`ParseTimeout`] grants of the request (all of it without a
/// context), and checkpoints that clock every
/// [`HEARTBEAT_INTERVAL_MILLIS`] while waiting. On a timeout the process
/// and its descendants are destroyed. `command`'s stdio is set here: stdin
/// a pipe left open (as Java's `ProcessBuilder`), stdout and stderr
/// captured.
pub fn execute(
    command: &mut Command,
    context: Option<&mut ParseContext>,
    requested_timeout_millis: i64,
    max_stdout_buffer: i32,
    max_stderr_buffer: i32,
) -> io::Result<FileProcessResult> {
    let (granted_timeout_millis, context) = match context {
        Some(c) => (grant(Some(&mut *c), requested_timeout_millis), Some(&*c)),
        None => (requested_timeout_millis, None),
    };
    if let Some(result) =
        fail_fast_if_no_granted_timeout(requested_timeout_millis, granted_timeout_millis)
    {
        return Ok(result);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut started = Started::spawn(command)?;
    let start = Instant::now();
    let out_gobbler = StreamGobbler::new(max_stdout_buffer);
    let err_gobbler = StreamGobbler::new(max_stderr_buffer);
    let out_done = gobble(&out_gobbler, started.child.stdout.take());
    let err_done = gobble(&err_gobbler, started.child.stderr.take());
    let mut exit = -1;
    let complete = wait_for_with_heartbeat(&mut started.child, context, granted_timeout_millis)?;
    let elapsed = elapsed_millis(start);
    if complete {
        if let Some(status) = started.child.try_wait()? {
            exit = exit_value(status);
        }
        join(&out_done, 1000);
        join(&err_done, 1000);
    } else {
        destroy_forcibly_with_descendants(&mut started.child);
        join(&out_done, 1000);
        join(&err_done, 1000);
        if wait_timeout(&mut started.child, 500)? {
            if let Some(status) = started.child.try_wait()? {
                exit = exit_value(status);
            }
        }
    }
    let out = out_gobbler.snapshot();
    let err = err_gobbler.snapshot();
    Ok(FileProcessResult {
        process_time_millis: elapsed,
        stderr_length: err.get_stream_length(),
        stdout_length: out.get_stream_length(),
        is_timeout: !complete,
        exit_value: exit,
        stdout: out.get_lines().join("\n"),
        stderr: err.get_lines().join("\n"),
        stdout_truncated: out.get_is_truncated(),
        stderr_truncated: err.get_is_truncated(),
        requested_timeout_millis,
        granted_timeout_millis,
    })
}

/// `execute(pb, context, requestedTimeoutMillis, stdoutRedirect,
/// maxStdErrBuffer)`: as [`execute`], with stdout written to
/// `stdout_redirect` (its parent directories made), whose size in bytes is
/// the stdout length.
pub fn execute_with_redirect(
    command: &mut Command,
    context: Option<&mut ParseContext>,
    requested_timeout_millis: i64,
    stdout_redirect: &Path,
    max_stderr_buffer: i32,
) -> io::Result<FileProcessResult> {
    if let Some(parent) = stdout_redirect
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
    {
        if !parent.is_dir() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let (granted_timeout_millis, context) = match context {
        Some(c) => (grant(Some(&mut *c), requested_timeout_millis), Some(&*c)),
        None => (requested_timeout_millis, None),
    };
    if let Some(result) =
        fail_fast_if_no_granted_timeout(requested_timeout_millis, granted_timeout_millis)
    {
        return Ok(result);
    }
    command
        .stdin(Stdio::piped())
        .stdout(File::create(stdout_redirect)?)
        .stderr(Stdio::piped());
    let mut started = Started::spawn(command)?;
    let start = Instant::now();
    let err_gobbler = StreamGobbler::new(max_stderr_buffer);
    let err_done = gobble(&err_gobbler, started.child.stderr.take());
    let mut exit = -1;
    let complete = wait_for_with_heartbeat(&mut started.child, context, granted_timeout_millis)?;
    let elapsed = elapsed_millis(start);
    if complete {
        if let Some(status) = started.child.try_wait()? {
            exit = exit_value(status);
        }
        join(&err_done, 1000);
    } else {
        destroy_forcibly_with_descendants(&mut started.child);
        join(&err_done, 1000);
    }
    let err = err_gobbler.snapshot();
    Ok(FileProcessResult {
        process_time_millis: elapsed,
        stderr_length: err.get_stream_length(),
        stdout_length: std::fs::metadata(stdout_redirect)?.len() as i64,
        is_timeout: !complete,
        exit_value: exit,
        stdout: String::new(),
        stderr: err.get_lines().join("\n"),
        stdout_truncated: false,
        stderr_truncated: err.get_is_truncated(),
        requested_timeout_millis,
        granted_timeout_millis,
    })
}

/// `checkCommand(checkCmd, errorValue...)`: whether the command runs (its
/// exit value is not one of `error_values`, by default 127, "command not
/// found"), waiting [`DEFAULT_CHECK_COMMAND_TIMEOUT_MILLIS`]. Java's
/// one-string overload is a one-element `check_cmd`.
pub fn check_command(check_cmd: &[&str], error_values: &[i32]) -> bool {
    check_command_with_timeout(
        check_cmd,
        DEFAULT_CHECK_COMMAND_TIMEOUT_MILLIS,
        error_values,
    )
}

/// `checkCommandWithTimeout(checkCmd, timeoutMillis, errorValue...)`: as
/// [`check_command`], with its own wait. A command that does not start,
/// or outlives the wait, fails.
pub fn check_command_with_timeout(
    check_cmd: &[&str],
    timeout_millis: i64,
    error_values: &[i32],
) -> bool {
    let error_values: &[i32] = if error_values.is_empty() {
        &[127]
    } else {
        error_values
    };
    let Some((program, args)) = check_cmd.split_first() else {
        return false;
    };
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let result = (|| -> io::Result<Option<i32>> {
        let mut started = Started::spawn(&mut command)?;
        let drain = StreamGobbler::new(0);
        let out_done = gobble(&drain, started.child.stdout.take());
        let err_done = gobble(&drain, started.child.stderr.take());
        if !wait_timeout(&mut started.child, timeout_millis)? {
            return Ok(None);
        }
        join(&out_done, 1000);
        join(&err_done, 1000);
        Ok(started.child.try_wait()?.map(exit_value))
    })();
    match result {
        Ok(Some(exit)) => {
            log::debug!("exit value for {program}: {exit}");
            !error_values.contains(&exit)
        }
        Ok(None) => {
            log::debug!("timed out trying to run {program}");
            false
        }
        Err(e) => {
            log::debug!("exception trying to run {program}: {e}");
            false
        }
    }
}

/// Waits up to `millis` for the process to exit (Java's
/// `waitFor(timeout, unit)`); zero or less checks once.
fn wait_timeout(child: &mut Child, millis: i64) -> io::Result<bool> {
    let deadline = Instant::now() + Duration::from_millis(millis.max(0) as u64);
    loop {
        if child.try_wait()?.is_some() {
            return Ok(true);
        }
        let now = Instant::now();
        if now >= deadline {
            return Ok(false);
        }
        thread::sleep((deadline - now).min(Duration::from_millis(10)));
    }
}

/// `waitForWithHeartbeat(p, context, timeoutMillis)`: waits for the
/// process in [`HEARTBEAT_INTERVAL_MILLIS`] steps, checkpointing the
/// context's [`ParseTimeout`] after each step that does not end it, so the
/// wait counts as progress. Zero or less checks once. True if the process
/// exited in time.
pub fn wait_for_with_heartbeat(
    child: &mut Child,
    context: Option<&ParseContext>,
    timeout_millis: i64,
) -> io::Result<bool> {
    let start = Instant::now();
    loop {
        let remaining = timeout_millis.saturating_sub(elapsed_millis(start));
        let poll = if remaining <= 0 {
            0
        } else {
            remaining.min(HEARTBEAT_INTERVAL_MILLIS)
        };
        if wait_timeout(child, poll)? {
            return Ok(true);
        }
        if remaining <= 0 {
            return Ok(false);
        }
        ParseTimeout::checkpoint_context(context);
    }
}
