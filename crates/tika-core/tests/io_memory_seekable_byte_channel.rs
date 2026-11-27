// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/MemorySeekableByteChannelTest.java`.
//! n/a: `testReadOnly` (the channel has no write/truncate methods).

mod common;

use std::io::Read;
use std::sync::Arc;

use common::{TempDir, panic_msg};
use tika_core::io::SeekableByteChannel;

const DATA: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

fn open(kind: &str, dir: &TempDir) -> SeekableByteChannel {
    if kind == "memory" {
        return SeekableByteChannel::memory(Arc::new(DATA.to_vec()), DATA.len());
    }
    let p = dir.path().join("msbc.bin");
    std::fs::write(&p, DATA).unwrap();
    SeekableByteChannel::open_file(&p).unwrap()
}

const KINDS: [&str; 2] = ["memory", "file"];

// Java: MemorySeekableByteChannelTest#testSequentialRead
#[test]
fn test_sequential_read() {
    let dir = TempDir::new();
    for kind in KINDS {
        let mut channel = open(kind, &dir);
        assert_eq!(DATA.len() as u64, channel.size().unwrap(), "{kind}");
        let mut buf = [0u8; 10];
        assert_eq!(10, channel.read(&mut buf).unwrap(), "{kind}");
        assert_eq!(&DATA[..10], &buf, "{kind}");
        assert_eq!(10, channel.position().unwrap(), "{kind}");
        let mut total = 10;
        loop {
            let n = channel.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            total += n;
        }
        assert_eq!(DATA.len(), total, "{kind}");
        channel.close();
    }
}

// Java: MemorySeekableByteChannelTest#testPositionRoundTripIncludingBeyondSize
#[test]
fn test_position_round_trip_including_beyond_size() {
    let dir = TempDir::new();
    for kind in KINDS {
        let mut channel = open(kind, &dir);
        channel.set_position(5).unwrap();
        assert_eq!(5, channel.position().unwrap(), "{kind}");
        let mut one = [0u8; 1];
        assert_eq!(1, channel.read(&mut one).unwrap(), "{kind}");
        assert_eq!(DATA[5], one[0], "{kind}");
        // a position beyond size is legal; position() echoes it and reads hit EOF
        let beyond = DATA.len() as i64 + 100;
        channel.set_position(beyond).unwrap();
        assert_eq!(beyond as u64, channel.position().unwrap(), "{kind}");
        assert_eq!(0, channel.read(&mut one).unwrap(), "{kind}");
        assert_eq!(beyond as u64, channel.position().unwrap(), "{kind}");
        assert_eq!(DATA.len() as u64, channel.size().unwrap(), "{kind}");
        channel.set_position(DATA.len() as i64).unwrap();
        assert_eq!(0, channel.read(&mut one).unwrap(), "{kind}");
        channel.close();
    }
}

// Java: MemorySeekableByteChannelTest#testNegativePositionRejected
#[test]
fn test_negative_position_rejected() {
    let dir = TempDir::new();
    for kind in KINDS {
        let channel = open(kind, &dir);
        assert_eq!(
            "negative position: -1",
            panic_msg(|| channel.set_position(-1)),
            "{kind}"
        );
        channel.close();
    }
}

// Java: MemorySeekableByteChannelTest#testZeroRemainingBufferReadsZero
#[test]
fn test_zero_remaining_buffer_reads_zero() {
    let dir = TempDir::new();
    for kind in KINDS {
        let mut channel = open(kind, &dir);
        assert_eq!(0, channel.read(&mut []).unwrap(), "{kind}");
        channel.close();
    }
}

// Java: MemorySeekableByteChannelTest#testClosedChannel
#[test]
fn test_closed_channel() {
    let dir = TempDir::new();
    for kind in KINDS {
        let mut channel = open(kind, &dir);
        channel.close();
        assert!(!channel.is_open(), "{kind}");
        assert!(channel.read(&mut [0u8; 1]).is_err(), "{kind}");
        assert!(channel.position().is_err(), "{kind}");
        assert!(channel.set_position(0).is_err(), "{kind}");
        assert!(channel.size().is_err(), "{kind}");
        channel.close(); // idempotent
    }
}

// Java: MemorySeekableByteChannelTest#testPartialLengthView
#[test]
fn test_partial_length_view() {
    // may expose a prefix of a larger array
    let mut channel = SeekableByteChannel::memory(Arc::new(DATA.to_vec()), 10);
    assert_eq!(10, channel.size().unwrap());
    let mut buf = [0u8; 100];
    assert_eq!(10, channel.read(&mut buf).unwrap());
    assert_eq!(0, channel.read(&mut buf).unwrap());
}
