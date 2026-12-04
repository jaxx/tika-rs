// SPDX-License-Identifier: Apache-2.0

//! `ProcessUtilsTest`, plus `StreamGobbler`, `FileProcessResult` and the
//! command-line escapes.
//!
//! Java spawns the OS `sleep` and `true` (and skips on Windows); these
//! tests run the test binary as a probe that sleeps or exits
//! ([`common::probe`]), so they run everywhere. The process-tree test
//! needs `sh` and stays Linux-only, as in Java.

mod common;

use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use common::probe;
use tika_core::config::{ParseTimeout, TimeoutLimits};
use tika_core::parser::ParseContext;
use tika_core::utils::file_process_result::FileProcessResult;
use tika_core::utils::process_utils;
use tika_core::utils::stream_gobbler::StreamGobbler;

#[test]
fn probe() {
    probe::run();
}

/// A command running the probe with these instructions.
fn probe_command(instructions: &[&str]) -> Command {
    let line = probe::command(instructions);
    let mut command = Command::new(&line[0]);
    command.args(&line[1..]);
    command
}

fn sleeping(millis: u64) -> Command {
    probe_command(&[&format!("sleep={millis}")])
}

/// Runs the probe once to completion, so a timed test's clock measures
/// the timeout rather than a first launch of the freshly built test
/// binary (which Windows Defender scans on CI, taking seconds).
fn warm_up_probe() {
    let status = probe_command(&["exit=0"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .expect("the probe starts");
    assert!(status.success());
}

// Java: ProcessUtilsTest#testHeartbeatFiresWhileProcessIsStillRunning
#[test]
fn test_heartbeat_fires_while_process_is_still_running() {
    let mut context = ParseContext::new();
    context.set(Some(TimeoutLimits::new(60_000, 60_000)));
    let parse_timeout: Arc<ParseTimeout> = ParseTimeout::get_or_create(Some(&mut context));
    let runner = std::thread::spawn(move || {
        let mut command = sleeping(6000);
        // surfaced through the assertion below if it prevents progress
        let _ = process_utils::execute(&mut command, Some(&mut context), 20_000, 1000, 1000);
    });
    // a generous multiple of HEARTBEAT_INTERVAL_MILLIS, well short of the
    // 6s the process takes
    std::thread::sleep(std::time::Duration::from_millis(3000));
    let since = parse_timeout.millis_since_last_progress();
    runner.join().unwrap();
    // without a checkpoint during the wait this would be >= 3000
    assert!(
        since < 3000,
        "expected a checkpoint to have fired while the process was still running: {since}"
    );
}

// Java: ProcessUtilsTest#testNullContextDoesNotThrow
#[test]
fn test_null_context_does_not_throw() {
    let result = process_utils::execute(&mut sleeping(0), None, 5_000, 1000, 1000).unwrap();
    assert!(!result.is_timeout());
}

// Java: ProcessUtilsTest#testNullContextGrantsRequestUnclippedEvenAboveDefaultOneHour
#[test]
fn test_null_context_grants_request_unclipped_even_above_default_one_hour() {
    let requested = TimeoutLimits::DEFAULT_TOTAL_TASK_TIMEOUT_MILLIS + 60_000;
    let result = process_utils::execute(&mut sleeping(0), None, requested, 1000, 1000).unwrap();
    assert!(!result.is_timeout());
    assert!(
        !result.is_clipped_by_remaining(),
        "a null context must not silently clip the request against a default-TimeoutLimits budget"
    );
    assert_eq!(requested, result.get_granted_timeout_millis());
}

// Java: ProcessUtilsTest#testTimeoutStillBoundsTheWait
#[test]
fn test_timeout_still_bounds_the_wait() {
    warm_up_probe();
    let start = Instant::now();
    let result = process_utils::execute(&mut sleeping(5000), None, 800, 1000, 1000).unwrap();
    let elapsed = start.elapsed().as_millis();
    assert!(
        result.is_timeout(),
        "a 5s sleep with an 800ms budget must time out"
    );
    assert!(
        elapsed < 4_000,
        "the wait must honour the timeout, not wait for the full sleep; took {elapsed}ms"
    );
}

fn probe_line(instructions: &[&str]) -> Vec<String> {
    probe::command(instructions)
}

fn as_strs(line: &[String]) -> Vec<&str> {
    line.iter().map(String::as_str).collect()
}

// Java: ProcessUtilsTest#testCheckCommandDefaultTimeoutStillWorksForAFastCommand
#[test]
fn test_check_command_default_timeout_still_works_for_a_fast_command() {
    let line = probe_line(&["exit=0"]);
    assert!(
        process_utils::check_command(&as_strs(&line), &[]),
        "a fast, well-behaved command must still succeed under the new default"
    );
}

// Java: ProcessUtilsTest#testCheckCommandCustomTimeoutBoundsASlowCommand
#[test]
fn test_check_command_custom_timeout_bounds_a_slow_command() {
    let line = probe_line(&["sleep=5000"]);
    warm_up_probe();
    let start = Instant::now();
    let result = process_utils::check_command_with_timeout(&as_strs(&line), 500, &[]);
    let elapsed = start.elapsed().as_millis();
    assert!(
        !result,
        "a command that outlives its timeout must report failure"
    );
    assert!(
        elapsed < 4_000,
        "check_command_with_timeout must honour its own timeout; took {elapsed}ms"
    );
}

fn zero_budget() -> ParseContext {
    let mut context = ParseContext::new();
    context.set(Some(TimeoutLimits::new(0, 0)));
    context
}

fn assert_subprocess_did_not_start(result: &FileProcessResult, elapsed: u128) {
    assert!(
        result.is_timeout(),
        "a process with a 0 timeout should time out without starting"
    );
    assert_eq!(0, result.get_granted_timeout_millis());
    assert_eq!(0, result.get_process_time_millis());
    assert_eq!(0, result.get_stdout_length());
    assert_eq!(0, result.get_stderr_length());
    assert!(
        elapsed < 4_000,
        "the fast path should not spawn; took {elapsed}ms"
    );
}

// Java: ProcessUtilsTest#testExecuteFailsFastIfTimeoutIsZero
#[test]
fn test_execute_fails_fast_if_timeout_is_zero() {
    let mut command = Command::new("non-existing-command-throwing-exception-if-executed");
    let mut context = zero_budget();
    let start = Instant::now();
    let result =
        process_utils::execute(&mut command, Some(&mut context), 5_000, 1000, 1000).unwrap();
    assert_subprocess_did_not_start(&result, start.elapsed().as_millis());
}

// Java: ProcessUtilsTest#testExecuteWithRedirectFailsFastIfTimeoutIsZero
#[test]
fn test_execute_with_redirect_fails_fast_if_timeout_is_zero() {
    let mut command = Command::new("non-existing-command-throwing-exception-if-executed");
    let mut context = zero_budget();
    let redirect = common_tmp("redirect-zero.out");
    let start = Instant::now();
    let result = process_utils::execute_with_redirect(
        &mut command,
        Some(&mut context),
        5_000,
        &redirect,
        1000,
    )
    .unwrap();
    assert_subprocess_did_not_start(&result, start.elapsed().as_millis());
}

fn common_tmp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("tika-rs-process-{}-{name}", std::process::id()))
}

// Java: ProcessUtilsTest#testStoppedWaitDestroysTheProcessesItStarted
// (the two rows without an interrupt: Rust threads cannot be interrupted)
#[cfg(target_os = "linux")]
#[test]
fn test_stopped_wait_destroys_the_processes_it_started() {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    fn processes_with(marker: &str) -> Vec<u32> {
        let mut system = System::new().unwrap();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
        );
        system
            .processes()
            .iter()
            .filter(|(_, p)| {
                let cmd: Vec<String> = p.cmd().iter().map(|a| a.to_string_lossy().into()).collect();
                // a zombie has no command line
                cmd.join(" ").contains(marker)
            })
            .map(|(pid, _)| pid.as_u32())
            .collect()
    }

    fn await_processes_with(marker: &str, count: usize, timeout_millis: u64) -> Vec<u32> {
        let deadline = Instant::now() + std::time::Duration::from_millis(timeout_millis);
        let mut found = processes_with(marker);
        while found.len() != count && Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            found = processes_with(marker);
        }
        found
    }

    for redirect in [false, true] {
        let suffix = std::process::id() % 1_000_000 + if redirect { 1 } else { 0 };
        let marker = format!("301.{suffix:06}");
        let mut bystander = Command::new("sleep")
            .arg(format!("302.{suffix:06}"))
            .spawn()
            .unwrap();
        let script = format!("sleep {marker}; true");
        let stdout_redirect = common_tmp(&format!("redirect-{redirect}.out"));
        let runner = std::thread::spawn(move || {
            let mut command = Command::new("sh");
            command.args(["-c", &script]);
            if redirect {
                process_utils::execute_with_redirect(
                    &mut command,
                    None,
                    2000,
                    &stdout_redirect,
                    1000,
                )
                .unwrap();
            } else {
                process_utils::execute(&mut command, None, 2000, 1000, 1000).unwrap();
            }
        });
        let running = await_processes_with(&marker, 2, 10_000);
        assert_eq!(
            2,
            running.len(),
            "sh and its sleep should be running: {running:?}"
        );
        runner.join().unwrap();
        let survivors = await_processes_with(&marker, 0, 2_000);
        assert!(
            survivors.is_empty(),
            "redirect={redirect}: processes outlived execute(): {survivors:?}"
        );
        assert!(
            bystander.try_wait().unwrap().is_none(),
            "a process execute() did not start was destroyed"
        );
        let _ = bystander.kill();
        let _ = bystander.wait();
    }
}

#[test]
fn output_is_captured_and_capped() {
    let mut command = probe_command(&["echo=one|two|three", "err=oops", "exit=3"]);
    let result = process_utils::execute(&mut command, None, 20_000, 1000, 1000).unwrap();
    assert!(!result.is_timeout());
    assert_eq!(3, result.get_exit_value());
    assert!(result.get_stdout().contains("one\ntwo\nthree"), "{result}");
    assert!(!result.is_stdout_truncated());
    assert!(result.get_stderr().contains("oops"), "{result}");
    assert!(!result.is_stderr_truncated());
    // stdout also holds libtest's "running 1 test" header, so a cap of 3 cuts it
    let mut command = probe_command(&["echo=one"]);
    let capped = process_utils::execute(&mut command, None, 20_000, 3, 1000).unwrap();
    assert!(capped.is_stdout_truncated(), "{capped}");
    assert!(capped.get_stdout().encode_utf16().count() <= 4, "{capped}");
    assert!(capped.get_stdout_length() > 3);
}

#[test]
fn redirected_stdout_is_measured_in_bytes() {
    let redirect = common_tmp("redirect.out");
    let mut command = probe_command(&["echo=hello"]);
    let result =
        process_utils::execute_with_redirect(&mut command, None, 20_000, &redirect, 1000).unwrap();
    let written = std::fs::read_to_string(&redirect).unwrap();
    assert!(written.contains("hello\n"));
    assert_eq!(written.len() as i64, result.get_stdout_length());
    assert_eq!("", result.get_stdout());
    std::fs::remove_file(redirect).unwrap();
}

#[test]
fn a_command_that_does_not_start() {
    assert!(
        process_utils::execute(
            &mut Command::new("no-such-program-tika-rs"),
            None,
            1000,
            10,
            10
        )
        .is_err()
    );
    assert!(!process_utils::check_command(
        &["no-such-program-tika-rs"],
        &[]
    ));
    assert!(!process_utils::check_command(&[], &[]));
    let line = probe_line(&["exit=127"]);
    assert!(
        !process_utils::check_command(&as_strs(&line), &[]),
        "127 is the default error"
    );
    let line = probe_line(&["exit=2"]);
    assert!(process_utils::check_command(&as_strs(&line), &[]));
    assert!(!process_utils::check_command(&as_strs(&line), &[1, 2]));
}

#[test]
fn stream_gobbler_lines_and_limits() {
    let gobbler = StreamGobbler::new(8);
    gobbler.run(&b"abc\r\ndef\rghij\nklm"[..]);
    let g = gobbler.snapshot();
    // 3 + 3 fit; "ghij" is cut to the 2 characters left; "klm" has none
    assert_eq!(&["abc", "def", "gh"], g.get_lines());
    assert_eq!(13, g.get_stream_length());
    assert!(g.get_is_truncated());

    let unlimited = StreamGobbler::new(i32::MAX);
    unlimited.run(&b"\n\na\n"[..]);
    assert_eq!(&["", "", "a"], unlimited.snapshot().get_lines());
    assert!(!unlimited.snapshot().get_is_truncated());

    // a negative limit keeps no lines, but still counts
    let counting = StreamGobbler::new(-1);
    counting.run("h\u{e9}\u{1F600}\n".as_bytes());
    assert!(counting.snapshot().get_lines().is_empty());
    assert_eq!(4, counting.snapshot().get_stream_length(), "UTF-16 units");
}

#[test]
fn file_process_result() {
    let mut r = FileProcessResult::new();
    assert_eq!(-1, r.get_exit_value());
    assert!(!r.is_clipped_by_remaining());
    r.set_requested_timeout_millis(10);
    r.set_granted_timeout_millis(5);
    assert!(r.is_clipped_by_remaining());
    r.set_stdout("out");
    assert_eq!(
        "FileProcessResult{stderr='', stdout='out', exitValue=-1, processTimeMillis=-1, \
         isTimeout=false, stdoutLength=-1, stderrLength=-1, stderrTruncated=false, \
         stdoutTruncated=false, requestedTimeoutMillis=10, grantedTimeoutMillis=5}",
        r.to_string()
    );
}

#[test]
fn command_line_escapes() {
    assert_eq!(None, process_utils::escape_command_line(None));
    let spaced = process_utils::escape_command_line(Some("a b")).unwrap();
    if cfg!(windows) {
        assert_eq!("\"a b\"", spaced);
        assert_eq!("a b", process_utils::unescape_command_line(&spaced));
    } else {
        assert_eq!("a b", spaced);
        assert_eq!("\"a b\"", process_utils::unescape_command_line("\"a b\""));
    }
    assert_eq!(
        Some("ab".to_string()),
        process_utils::escape_command_line(Some("ab"))
    );
}
