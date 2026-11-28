// SPDX-License-Identifier: Apache-2.0

//! Port of `MockParserTest`. Java interrupts the parser's thread; here the
//! mock's emulated interrupt flag ([`common::mock::ThreadFlags`]) stands
//! in for `Thread.interrupt()`.

mod common;

use std::sync::Arc;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use common::mock::{
    MockParser, ThreadFlags, assert_contains_count, current_thread_flags, get_recursive_metadata,
};
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::parser::{ParseContext, Parser};
use tika_core::sax::DefaultHandler;

// Java: MockParserTest#testFakeload
#[test]
fn test_fakeload() {
    // just make sure there aren't any exceptions
    get_recursive_metadata("mock_fakeload.xml", &mut ParseContext::new());
}

// Java: MockParserTest#testTimes
#[test]
fn test_times() {
    let list = get_recursive_metadata("mock_times.xml", &mut ParseContext::new());
    let content = list[0].get(&tika_core_properties::TIKA_CONTENT).unwrap();
    assert_contains_count("hello", content, 30);
}

/// Runs `<mock>action</mock>` on a new thread; returns its flags.
fn start_parser(action: &str) -> (JoinHandle<()>, Arc<ThreadFlags>) {
    let xml = format!("<mock>{action}</mock>").into_bytes();
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || {
        tx.send(current_thread_flags()).unwrap();
        let mut tis = TikaInputStream::from_bytes(xml);
        MockParser::new()
            .parse(
                &mut tis,
                &mut DefaultHandler,
                &mut Metadata::new(),
                &mut ParseContext::new(),
            )
            .unwrap();
    });
    (t, rx.recv().unwrap())
}

/// Returns once the parser thread is inside the hang's sleep.
fn start_hang(interruptible: &str, millis: u64) -> (JoinHandle<()>, Arc<ThreadFlags>) {
    let (t, flags) = start_parser(&format!(
        "<hang millis=\"{millis}\" interruptible=\"{interruptible}\"/>"
    ));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !flags.is_sleeping() {
        assert!(Instant::now() < deadline, "hang never started sleeping");
        std::thread::sleep(Duration::from_millis(10));
    }
    (t, flags)
}

/// `t.join(millis)`: whether the thread ended in time.
fn join_within(t: &JoinHandle<()>, millis: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(millis);
    while !t.is_finished() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

// Java: MockParserTest#testHangInterruptible
#[test]
fn test_hang_interruptible() {
    let (t, flags) = start_hang("true", 10_000);
    flags.interrupt();
    assert!(
        join_within(&t, 2_000),
        "interruptible hang should end on interrupt"
    );
    t.join().unwrap();
}

/// Timeout tests rely on this: a hang that honoured interrupts would end
/// without the fork being killed.
// Java: MockParserTest#testHangNotInterruptible
#[test]
fn test_hang_not_interruptible() {
    let (t, flags) = start_hang("false", 600);
    flags.interrupt();
    assert!(
        !join_within(&t, 300),
        "non-interruptible hang must outlive the interrupt"
    );
    assert!(join_within(&t, 5_000));
    t.join().unwrap();
}

/// Pins pulse_millis being read from its own attribute: if it fell back to
/// millis, no check would run for 10 s.
// Java: MockParserTest#testHeavyHangInterruptible
#[test]
fn test_heavy_hang_interruptible() {
    let (t, flags) = start_parser(
        "<hang millis=\"10000\" pulse_millis=\"10\" heavy=\"true\" interruptible=\"true\"/>",
    );
    std::thread::sleep(Duration::from_millis(50));
    flags.interrupt();
    assert!(
        join_within(&t, 2_000),
        "heavy hang should notice the interrupt within a pulse"
    );
    t.join().unwrap();
}
