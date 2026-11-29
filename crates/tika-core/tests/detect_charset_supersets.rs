// SPDX-License-Identifier: Apache-2.0

//! Port of `CharsetSupersetsTest`.

use tika_core::detect::charset_supersets::{decode_as, jdk_decode_as, superset_of};
use tika_core::java::nio::charset::Charset;

fn cs(name: &str) -> Charset {
    Charset::for_name(name).unwrap()
}

fn name(detected: &str) -> Option<&'static str> {
    superset_of(Some(cs(detected))).map(|c| c.name())
}

// Java: CharsetSupersetsTest#mapsLegacyCjkToVendorSupersets
#[test]
fn maps_legacy_cjk_to_vendor_supersets() {
    assert_eq!(Some("x-windows-949"), name("EUC-KR"));
    assert_eq!(Some("x-Big5-HKSCS-WHATWG"), name("Big5"));
    assert_eq!(Some("x-Big5-HKSCS-WHATWG"), name("Big5-HKSCS"));
    assert_eq!(Some("GB18030"), name("GB2312"));
    assert_eq!(Some("GB18030"), name("GBK"));
    assert_eq!(Some("windows-31j"), name("Shift_JIS"));
    assert_eq!(Some("x-eucJP-Open-WHATWG"), name("EUC-JP"));
    assert_eq!(Some("x-eucJP-Open-WHATWG"), name("x-eucJP-Open"));
    assert_eq!(Some("x-windows-50221"), name("ISO-2022-JP"));
}

// Java: CharsetSupersetsTest#returnsNullWhenNoSuperset
#[test]
fn returns_null_when_no_superset() {
    assert_eq!(None, superset_of(None));
    assert_eq!(None, superset_of(Some(cs("UTF-8"))));
    assert_eq!(None, superset_of(Some(cs("windows-1252"))));
    // superset targets have no further superset
    assert_eq!(None, superset_of(Some(cs("GB18030"))));
    assert_eq!(None, superset_of(Some(decode_as(cs("Big5")))));
}

// Java: CharsetSupersetsTest#jdkDecodeAsLeavesBrowserPatchOff
#[test]
fn jdk_decode_as_leaves_browser_patch_off() {
    assert_eq!("Big5-HKSCS", jdk_decode_as(cs("Big5")).name());
    assert_eq!("Big5-HKSCS", jdk_decode_as(cs("Big5-HKSCS")).name());
    assert_eq!("windows-31j", jdk_decode_as(cs("Shift_JIS")).name());
    assert_eq!(cs("UTF-8"), jdk_decode_as(cs("UTF-8")));
}

// Java: CharsetSupersetsTest#supersetRecoversVendorExtensionChars
#[test]
fn superset_recovers_vendor_extension_chars() {
    // NEC special U+2460 (circled one) under the supersets. Java first
    // shows the strict JDK base (Shift_JIS, EUC-JP, ISO-2022-JP) giving
    // U+FFFD; those decode with the WHATWG decoders here, which have the
    // extensions too, so that half is not ported.
    let sjis = [0x87, 0x40];
    assert_eq!(
        "\u{2460}",
        cs(name("Shift_JIS").unwrap()).decode(&sjis).unwrap()
    );
    let eucjp = [0xAD, 0xA1];
    assert_eq!(
        "\u{2460}",
        superset_of(Some(cs("EUC-JP")))
            .unwrap()
            .decode(&eucjp)
            .unwrap()
    );
    // "日①".getBytes("x-windows-50221")
    let jis = [0x1B, 0x24, 0x42, 0x46, 0x7C, 0x2D, 0x21, 0x1B, 0x28, 0x42];
    assert_eq!(
        "\u{65e5}\u{2460}",
        cs(name("ISO-2022-JP").unwrap()).decode(&jis).unwrap()
    );
}

// Java: CharsetSupersetsTest#singleByteDecodeAsBrowserCodePage
#[test]
fn single_byte_decode_as_browser_code_page() {
    assert_eq!(Some("windows-1252"), name("ISO-8859-1"));
    assert_eq!(Some("windows-1254"), name("ISO-8859-9"));
    assert_eq!(Some("x-windows-874"), name("TIS-620"));
    assert_eq!(Some("x-windows-874"), name("ISO-8859-11"));
    // 0x92 is a C1 control under ISO-8859-1, a right single quote on real pages
    assert_eq!(
        "\u{2019}",
        cs(name("ISO-8859-1").unwrap()).decode(&[0x92]).unwrap()
    );
    for narrow in ["ISO-8859-1", "ISO-8859-9", "TIS-620", "ISO-8859-11"] {
        let n = cs(narrow);
        let w = cs(name(narrow).unwrap());
        for b in 0..=255u8 {
            if (0x80..0xA0).contains(&b) {
                continue;
            }
            let expected = n.decode(&[b]).unwrap();
            if expected != "\u{FFFD}" {
                assert_eq!(expected, w.decode(&[b]).unwrap(), "{narrow} byte {b}");
            }
        }
    }
}
