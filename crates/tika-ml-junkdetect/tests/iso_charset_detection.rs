// SPDX-License-Identifier: Apache-2.0

//! Port of `IsoCharsetDetectionTest` (TIKA-5019): undeclared ISO-8859-5/6/7
//! text does not come back as a windows sibling or CJK.

mod common;

use common::{detect_default, get_bytes};

// Java: IsoCharsetDetectionTest#detectsUndeclared
#[test]
fn detects_undeclared() {
    for (charset, text) in [
        ("ISO-8859-6", "جديد للوقاية من العنف وإساءة معاملة الأطفال."),
        (
            "ISO-8859-5",
            "Новая программа по профилактике насилия и жестокого обращения с детьми.",
        ),
        (
            "ISO-8859-7",
            "Άρθρα για την πρόληψη της βίας και της κακοποίησης των παιδιών.",
        ),
        (
            "windows-1253",
            "Άρθρα για την πρόληψη της βίας και της κακοποίησης των παιδιών.",
        ),
    ] {
        for repeat in [1, 20] {
            let results = detect_default(&get_bytes(&text.repeat(repeat), charset));
            assert!(!results.is_empty(), "{charset} x{repeat}");
            assert_eq!(
                charset,
                results[0].get_decode_as().name(),
                "{charset} x{repeat}"
            );
        }
    }
}
