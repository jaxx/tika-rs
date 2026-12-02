// SPDX-License-Identifier: Apache-2.0

//! Port of `LoneWideArbitrationTest`: a statistical UTF-16/32 pick is never
//! Mojibuster's only candidate, and the junk filter keeps whichever decode
//! reads as text.

mod common;

use std::sync::{Arc, Mutex};

use common::{bundled, cs, decode, get_bytes};
use tika_core::detect::{EncodingDetector, EncodingDetectorContext, ResultType};
use tika_core::io::TikaInputStream;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;
use tika_encoding_detector_mojibuster::MojibusterEncodingDetector;
use tika_ml_junkdetect::JunkFilterEncodingDetector;

fn is_wide(cs: Charset) -> bool {
    cs.name().starts_with("UTF-16") || cs.name().starts_with("UTF-32")
}

/// Mojibuster then the junk filter, as DefaultEncodingDetector runs them.
fn chain(bytes: &[u8]) -> Charset {
    let mojibuster = MojibusterEncodingDetector::new().unwrap();
    let junk_filter = JunkFilterEncodingDetector::with_model(Some(bundled()));
    let ctx = Arc::new(Mutex::new(EncodingDetectorContext::new()));
    let mut pc = ParseContext::new();
    pc.set_arc(Some(Arc::clone(&ctx)));
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    let moji = mojibuster
        .detect(Some(&mut tis), &mut Metadata::new(), &mut pc)
        .unwrap();
    assert!(!moji.is_empty());
    if moji[0].get_result_type() == ResultType::Statistical && is_wide(moji[0].get_charset()) {
        assert!(
            moji.iter().any(|r| !is_wide(r.get_charset())),
            "statistical wide pick returned alone: {moji:?}"
        );
    }
    ctx.lock()
        .unwrap()
        .add_result(moji.clone(), "MojibusterEncodingDetector");
    let out = junk_filter
        .detect(Some(&mut tis), &mut Metadata::new(), &mut pc)
        .unwrap();
    let picked = if out.is_empty() { &moji } else { &out };
    picked[0].get_charset()
}

fn irc_log() -> String {
    let nicks = ["<alice>", "<bob>", "<carol>"];
    (0..40)
        .map(|i| {
            format!(
                "{} the build on \u{3}{}branch-{i}\u{3} is \u{2}green\u{f} again, see ticket {} for the \u{1f}underlined\u{f} notes\r\n",
                nicks[i % 3],
                4 + i % 9,
                1000 + i
            )
        })
        .collect()
}

fn dos_banner() -> String {
    let mut sb = String::from("\u{7}\u{7} WELCOME TO THE BOARD \u{7}\u{7}\r\n");
    for i in 0..30 {
        sb.push_str(&format!(
            "\u{1} item {i}: press any key to continue the download \u{14}\r\n"
        ));
    }
    sb.push('\u{1a}');
    sb
}

// Java: LoneWideArbitrationTest#asciiWithControlsIsNotUtf16
#[test]
fn ascii_with_controls_is_not_utf16() {
    for text in [irc_log(), dos_banner()] {
        let bytes = text.into_bytes();
        let pick = chain(&bytes);
        assert!(!is_wide(pick), "{}", pick.name());
        // 7-bit bytes decode identically under every ASCII superset
        assert_eq!(decode(&bytes, "windows-1252"), decode(&bytes, pick.name()));
    }
}

// Java: LoneWideArbitrationTest#bomlessUtf16TextStaysUtf16
#[test]
fn bomless_utf16_text_stays_utf16() {
    let texts = [
        "The committee met on Tuesday to review the budget for the coming year. Members agreed that the library extension should proceed, and that the café on the ground floor would reopen.",
        "北京是中华人民共和国的首都，也是全国的政治和文化中心。这座城市有三千多年的建城历史。",
        "وقال الوزير إن الحكومة ستعمل على تحسين الخدمات الصحية في جميع المناطق خلال العام المقبل.",
    ];
    for charset in ["UTF-16LE", "UTF-16BE"] {
        for text in texts {
            assert_eq!(
                cs(charset),
                chain(&get_bytes(text, charset)),
                "{}",
                text.chars().take(12).collect::<String>()
            );
        }
    }
}
