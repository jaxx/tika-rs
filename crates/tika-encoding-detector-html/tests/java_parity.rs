// SPDX-License-Identifier: Apache-2.0

//! Both detectors and the two WHATWG charsets against Tika 4 on JDK 21
//! (`fixtures/java_html_probe.tsv`, from `tools/html-encoding/HtmlProbe.java`).

use tika_core::detect::EncodingDetector;
use tika_core::io::TikaInputStream;
use tika_core::java::nio::charset::Charset;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;
use tika_encoding_detector_html::HtmlEncodingDetector;
use tika_encoding_detector_html::charsetdetector::StandardHtmlEncodingDetector;
use tika_encoding_detector_html::charsetdetector::charsets::{
    replacement_charset, x_user_defined_charset,
};

const PROBE: &str = include_str!("fixtures/java_html_probe.tsv");

fn unhex(h: &str) -> Vec<u8> {
    (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn detect(detector: &dyn EncodingDetector, bytes: &[u8]) -> String {
    let mut tis = TikaInputStream::from_bytes(bytes.to_vec());
    let results = detector
        .detect(
            Some(&mut tis),
            &mut Metadata::new(),
            &mut ParseContext::new(),
        )
        .unwrap();
    results
        .first()
        .map_or("-".to_string(), |r| r.get_charset().name().to_string())
}

fn units(s: &str) -> String {
    s.encode_utf16().map(|u| format!("{u:04X}")).collect()
}

#[test]
fn detectors_match_java() {
    let mut failures = Vec::new();
    let mut n = 0;
    for line in PROBE.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "decode" {
            continue;
        }
        n += 1;
        let bytes = unhex(f[0]);
        let html = detect(&HtmlEncodingDetector::new(), &bytes);
        let standard = detect(&StandardHtmlEncodingDetector::new(), &bytes);
        if (html.as_str(), standard.as_str()) != (f[1], f[2]) {
            failures.push(format!(
                "{:?}: java {} / {}, rust {html} / {standard}",
                String::from_utf8_lossy(&bytes),
                f[1],
                f[2]
            ));
        }
    }
    assert!(n > 70, "{n} inputs");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn whatwg_charsets_decode_as_java() {
    let mut n = 0;
    for line in PROBE.lines().filter(|l| l.starts_with("decode\t")) {
        let f: Vec<&str> = line.split('\t').collect();
        let cs: Charset = match f[1] {
            "replacement" => replacement_charset(),
            "x-user-defined" => x_user_defined_charset(),
            other => panic!("{other}"),
        };
        assert_eq!(cs.name(), f[1]);
        assert_eq!(f[3], units(&cs.decode(&unhex(f[2])).unwrap()), "{line}");
        n += 1;
    }
    assert_eq!(12, n);
}
