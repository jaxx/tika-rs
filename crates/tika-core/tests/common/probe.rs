// SPDX-License-Identifier: Apache-2.0

//! A probe program for the process tests: the test binary itself, re-run
//! with only its `probe` test selected. Java's tests start the OS `sleep`
//! and `true` commands, or a second JVM (`InputFileProbe`); this runs the
//! same way on every OS.
//!
//! A test file using it defines `#[test] fn probe() { probe::run() }`.
//! The probe's instructions are free test-filter arguments that match no
//! test, each `probe:<instruction>`:
//! - `sleep=<millis>`: sleep that long;
//! - `echo=<text>`: print the text (`|` for a newline) to stdout;
//! - `err=<text>`: the same, to stderr;
//! - `input=<path>`: `InputFileProbe`: print `arg=<path>`, an `entry=<name>`
//!   line per file in its directory (sorted) and `content=<the file>`;
//! - `write=<path>`: write `written by the probe` to the file;
//! - `cat=`: copy stdin to stdout;
//! - `exit=<code>`: exit with that code (otherwise 0).

use std::io::Write;
use std::path::Path;
use std::time::Duration;

const PREFIX: &str = "probe:";

/// The command line that runs this test binary as the probe.
pub fn command(instructions: &[&str]) -> Vec<String> {
    let mut command = vec![
        std::env::current_exe()
            .expect("the test binary")
            .to_string_lossy()
            .into_owned(),
        "probe".to_string(),
        "--exact".to_string(),
        "--nocapture".to_string(),
        "--test-threads=1".to_string(),
    ];
    command.extend(instructions.iter().map(|i| format!("{PREFIX}{i}")));
    command
}

/// Carries out the instructions this binary was started with; nothing
/// when it was started as a test run.
pub fn run() {
    let instructions: Vec<String> = std::env::args()
        .filter_map(|a| a.strip_prefix(PREFIX).map(str::to_string))
        .collect();
    if instructions.is_empty() {
        return;
    }
    let mut out = std::io::stdout();
    // after libtest's "running 1 test" line
    writeln!(out).unwrap();
    let mut code = 0;
    for instruction in instructions {
        let (what, value) = instruction.split_once('=').expect("what=value");
        match what {
            "sleep" => std::thread::sleep(Duration::from_millis(value.parse().unwrap())),
            "echo" => writeln!(out, "{}", value.replace('|', "\n")).unwrap(),
            "err" => eprintln!("{}", value.replace('|', "\n")),
            "input" => {
                let input = Path::new(value);
                writeln!(out, "arg={value}").unwrap();
                let mut names: Vec<String> = std::fs::read_dir(input.parent().unwrap())
                    .unwrap()
                    .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect();
                names.sort();
                for name in names {
                    writeln!(out, "entry={name}").unwrap();
                }
                let content = std::fs::read_to_string(input).unwrap();
                writeln!(out, "content={content}").unwrap();
            }
            "write" => std::fs::write(value, "written by the probe").unwrap(),
            "cat" => {
                std::io::copy(&mut std::io::stdin(), &mut out).unwrap();
            }
            "exit" => code = value.parse().unwrap(),
            _ => panic!("unknown probe instruction {what}"),
        }
    }
    out.flush().unwrap();
    std::io::stderr().flush().unwrap();
    std::process::exit(code);
}

/// `InputFileProbe.values`: the values of the stdout lines with `prefix`.
pub fn values(stdout: &str, prefix: &str) -> Vec<String> {
    stdout
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .filter_map(|l| l.strip_prefix(prefix).map(str::to_string))
        .collect()
}
