// SPDX-License-Identifier: Apache-2.0

//! Port of `TextDetectorTest` and `TextBinaryClassifierTest`, plus
//! `TextStatistics` checks.

mod common;

use std::io::Read;

use common::JavaRandom;
use tika_core::detect::{Detector, TextDetector, TextStatistics, text_binary_classifier};
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::{MimeTypes, OCTET_STREAM, TEXT_PLAIN};
use tika_core::parser::ParseContext;

fn detect(data: &[u8]) -> tika_core::mime::MediaType {
    let mut tis = TikaInputStream::from_bytes(data.to_vec());
    let t = TextDetector::new()
        .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
        .unwrap();
    // Test that the stream has been reset
    let mut all = Vec::new();
    tis.read_to_end(&mut all).unwrap();
    assert_eq!(data, &all[..]);
    t
}

fn assert_text(data: &[u8]) {
    assert_eq!(*TEXT_PLAIN, detect(data));
}

fn assert_not_text(data: &[u8]) {
    assert_eq!(*OCTET_STREAM, detect(data));
}

// Java: TextDetectorTest#testDetectNull
#[test]
fn test_detect_null() {
    let t = TextDetector::new()
        .detect(None, &mut Metadata::new(), &ParseContext::new())
        .unwrap();
    assert_eq!(*OCTET_STREAM, t);
}

// Java: TextDetectorTest#testDetectEmpty
#[test]
fn test_detect_empty() {
    assert_not_text(&[]);
}

// Java: TextDetectorTest#testDetectText
#[test]
fn test_detect_text() {
    assert_text(b"Hello, World!");
    assert_text(b" \t\r\n");
    assert_not_text(&[0xFF, 0xFE, 0xFD, 0x09, 0x0A, 0x0C, 0x0D, 0x1B]);
    assert_not_text(&[0]);
    assert_not_text(b"Hello\0");

    let mut data = vec![b'.'; 512];
    assert_text(&data);
    data[100..110].fill(0x1f);
    assert_text(&data); // almost text
    data[100..111].fill(0x1f);
    assert_not_text(&data); // too many control chars
    data.fill(0x1f);
    assert_not_text(&data);

    let mut data = vec![b'.'; 513];
    data[0] = 0x1f;
    assert_text(&data);
    data[100..150].fill(0x83);
    assert_text(&data); // almost text
    data[100..200].fill(0x83);
    assert_not_text(&data); // too many non-ASCII
    data.fill(0x1f);
    assert_not_text(&data);
}

#[test]
fn bytes_to_test_limits_the_read() {
    let mut data = vec![b'a'; 20];
    data.extend_from_slice(&[0u8; 20]);
    let detector = TextDetector::with_bytes_to_test(20);
    let mut tis = TikaInputStream::from_bytes(data);
    let t = detector
        .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
        .unwrap();
    assert_eq!(*TEXT_PLAIN, t);
    let detector = TextDetector::with_bytes_to_test(0);
    let t = detector
        .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
        .unwrap();
    assert_eq!(*OCTET_STREAM, t);
}

#[test]
fn text_statistics_counts() {
    let mut s = TextStatistics::new();
    s.add_data(b"ab\t\x01\xC3\xA9");
    assert_eq!(6, s.count());
    assert_eq!(1, s.count_of(b'a'));
    assert_eq!(1, s.count_control());
    assert_eq!(3, s.count_safe_ascii());
    assert_eq!(2, s.count_eight_bit());
    // one control byte in six is over the 2% allowance
    assert!(!s.looks_like_utf8());
    assert!(!s.is_mostly_ascii());
    let mut u = TextStatistics::new();
    u.add_data("caf{e9} na{ef}ve {2014} ok".as_bytes());
    assert!(u.looks_like_utf8());
    assert!(!TextStatistics::new().is_mostly_ascii());
    assert!(!TextStatistics::new().looks_like_utf8());
}

// ---- TextBinaryClassifierTest ----

const RUSSIAN: &str = "Банк России сообщает, что с 1 июля изменяются правила расчёта \
    обязательных резервов для кредитных организаций.\r\nПросим довести настоящее письмо до \
    сведения всех заинтересованных лиц и обеспечить его исполнение в установленный срок.\r\n";
const CHINESE: &str = "关于做好二〇一九年度预算执行情况审计工作的通知\r\n各区县人民政府，\
    市政府各部门：为进一步加强财政资金管理，提高资金使用效益，现将有关事项通知如下。\r\n\
    一、高度重视审计工作，切实落实主体责任。二、严格按照规定时限报送材料。\r\n";
const JAPANESE: &str = "第三十回全国大会のご案内\n日時：二〇一八年十月十三日（土）午前十時より\n\
    会場：東京国際フォーラム　ホールＢ\n参加をご希望の方は、事務局までお申し込みください。\n\
    詳しくは当会ホームページをご覧ください。皆様のご参加をお待ちしております。\n";
const ENGLISH: &str = "Release notes for version 2.4.1\n\n\
    Fixed a crash when the configuration file contains an empty section.\n\
    The installer now keeps existing settings when upgrading in place.\n\
    Thanks to everyone who reported problems on the mailing list.\n";

fn repeat(unit: &[u8], times: usize) -> Vec<u8> {
    unit.repeat(times)
}

fn encode(s: &str, label: &str) -> Vec<u8> {
    let enc = encoding_rs::Encoding::for_label(label.as_bytes()).unwrap();
    let (bytes, _, unmappable) = enc.encode(s);
    assert!(!unmappable, "{label}");
    bytes.into_owned()
}

fn assert_tb_text(data: &[u8]) {
    let p = text_binary_classifier::probability(data);
    assert!(text_binary_classifier::is_text(data), "p={p}");
}

fn assert_tb_binary(data: &[u8]) {
    let p = text_binary_classifier::probability(data);
    assert!(!text_binary_classifier::is_text(data), "p={p}");
}

// Java: TextBinaryClassifierTest#legacyAndUnicodeText
#[test]
fn legacy_and_unicode_text() {
    assert_tb_text(&repeat(&encode(RUSSIAN, "windows-1251"), 4));
    assert_tb_text(&repeat(&encode(CHINESE, "GB18030"), 4));
    assert_tb_text(&repeat(&encode(JAPANESE, "EUC-JP"), 4));
    assert_tb_text(&repeat(&encode(JAPANESE, "Shift_JIS"), 4));
    let all = format!("{RUSSIAN}{CHINESE}{ENGLISH}");
    assert_tb_text(&repeat(all.as_bytes(), 3));
}

// Java: TextBinaryClassifierTest#textWithControls
#[test]
fn text_with_controls() {
    let log = "2019-03-04 10:15:02 INFO  starting worker pool size=8\n\
               2019-03-04 10:15:03 WARN  disk usage at 91% on /var\u{7}\n\
               2019-03-04 10:15:09 INFO  checkpoint written in 412 ms\n\u{c}\
               2019-03-04 10:16:00 INFO  shutting down\n";
    assert_tb_text(&repeat(log.as_bytes(), 6));

    // a preallocated log whose middle block was never written
    let mut hole = repeat(log.as_bytes(), 12);
    let third = hole.len() / 3;
    hole[third..third + 600].fill(0);
    assert_tb_text(&hole);

    // an installer log with a backspace-driven progress counter
    let mut sb = String::from("Extracting files to C:\\Program Files\\Example\r\n");
    for pct in (0..=100).step_by(5) {
        sb.push_str(&format!("{pct:>3}%"));
        sb.push_str("\u{8}\u{8}\u{8}\u{8}");
    }
    sb.push_str("\r\nInstallation finished. Restart the computer to complete setup.\r\n");
    assert_tb_text(&repeat(sb.as_bytes(), 4));
}

// Java: TextBinaryClassifierTest#binary
#[test]
fn binary() {
    let mut random = vec![0u8; 8192];
    JavaRandom::new(5029).next_bytes(&mut random);
    assert_tb_binary(&random);

    let mut unit = vec![0xC7u8; 10];
    unit.push(b'\n');
    assert_tb_binary(&repeat(&unit, 40));

    let pcm: Vec<u8> = (0..4000)
        .map(|i| {
            let v =
                128.0 + 90.0 * (2.0 * std::f64::consts::PI * 440.0 * f64::from(i) / 8000.0).sin();
            (v as i32) as u8
        })
        .collect();
    assert_tb_binary(&pcm);

    // Elf64_Sym records: name, info, other, shndx, value, size
    let mut sym = Vec::new();
    for i in 0..64u64 {
        sym.extend_from_slice(&(1 + 17 * i as u32).to_le_bytes());
        sym.push(0x12);
        sym.push(0);
        sym.extend_from_slice(&14u16.to_le_bytes());
        sym.extend_from_slice(&(0x401000 + 0x40 * i).to_le_bytes());
        sym.extend_from_slice(&(32 + i).to_le_bytes());
    }
    assert_eq!(24 * 64, sym.len());
    assert_tb_binary(&sym);
}

// Java: TextBinaryClassifierTest#printableAsciiIsText
#[test]
fn printable_ascii_is_text() {
    // a low-diversity payload the model alone scores binary (p 0.79)
    let runs = b"XXXXXXXXXXYYYYYYYYYY";
    assert!(text_binary_classifier::probability(runs) < 0.837);
    assert_tb_text(runs);
}

// Java: TextBinaryClassifierTest#shortInputIsNotClassified
#[test]
fn short_input_is_not_classified() {
    assert!(!text_binary_classifier::is_text(b"fifteen bytes!!"));
}

// Java: TextBinaryClassifierTest#mimeTypesUsesClassifier
#[test]
fn mime_types_uses_classifier() {
    let types = MimeTypes::get_default_mime_types();
    let detect = |data: Vec<u8>| {
        let mut tis = TikaInputStream::from_bytes(data);
        types
            .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
            .unwrap()
    };
    let russian = repeat(&encode(RUSSIAN, "windows-1251"), 4);
    assert_eq!(*TEXT_PLAIN, detect(russian));
    let fill = repeat(&[0xC7, 0xC7, 0xC7, 0xC7, 0x0A], 60);
    assert_eq!(*OCTET_STREAM, detect(fill));
    // 15 bytes stay on the control-byte check
    assert_eq!(*TEXT_PLAIN, detect(b"fifteen bytes!!".to_vec()));
    assert_eq!(*OCTET_STREAM, detect((1..=15).collect()));
}

#[test]
fn model_shape() {
    assert_eq!(35, text_binary_classifier::FEATURES.len());
    assert_eq!(0.0, text_binary_classifier::probability(&[]));
    let f = text_binary_classifier::features(b"hello world\n");
    assert_eq!(12f64.ln() / 2f64.ln(), f[0]);
}
