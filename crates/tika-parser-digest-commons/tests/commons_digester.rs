// SPDX-License-Identifier: Apache-2.0

//! Not a Java test (the module has none): digests of a known input, as
//! Java's `tika-app -m --digest=X` prints them.

use tika_core::digest::{Algorithm, DigestDef, Digester, DigesterFactory, Encoding};
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;
use tika_parser_digest_commons::{CommonsDigester, CommonsDigesterFactory, UnsupportedAlgorithm};

/// The bytes of the CLI probe's `blob.bin`.
const BLOB: &[u8] = b"\x00\x01\x02\xff\xfe binary \x80\x81 data";

fn digest(d: &dyn Digester) -> Metadata {
    let mut tis = TikaInputStream::from_bytes(BLOB.to_vec());
    let mut m = Metadata::new();
    d.digest(&mut tis, &mut m, &ParseContext::new()).unwrap();
    m
}

#[test]
fn digests_as_tika_app() {
    let m = digest(&*CommonsDigesterFactory::new().build());
    assert_eq!(
        Some("9c61bcfd23421d97c6fe38ca585ee1d1"),
        m.get("tk:digest:MD5")
    );

    let d = CommonsDigester::with_algorithms(&[Algorithm::Sha256, Algorithm::Md2]).unwrap();
    let m = digest(&d);
    assert_eq!(
        Some("bc8e70af528b8707ac108075008d153c9222ab822d64953990744edbde26e1ff"),
        m.get("tk:digest:SHA-256")
    );
    assert!(m.get("tk:digest:MD2").is_some());
}

#[test]
fn encodings() {
    let d = CommonsDigester::new(&[
        DigestDef::with_encoding(Algorithm::Md5, Encoding::Base32),
        DigestDef::with_encoding(Algorithm::Md5, Encoding::Base64),
    ])
    .unwrap();
    let m = digest(&d);
    let b32 = DigestDef::with_encoding(Algorithm::Md5, Encoding::Base32).metadata_key();
    let b64 = DigestDef::with_encoding(Algorithm::Md5, Encoding::Base64).metadata_key();
    // MD5 9c61bcfd23421d97c6fe38ca585ee1d1
    assert_eq!(
        Some("TRQ3Z7JDIIOZPRX6HDFFQXXB2E======"),
        m.get(b32.as_str())
    );
    assert_eq!(Some("nGG8/SNCHZfG/jjKWF7h0Q=="), m.get(b64.as_str()));
}

#[test]
fn sha3_is_left_to_bouncy_castle() {
    let err = CommonsDigester::with_algorithms(&[Algorithm::Sha3_256]).unwrap_err();
    assert_eq!(UnsupportedAlgorithm(Algorithm::Sha3_256), err);
    assert_eq!(
        "CommonsDigester does not support SHA3_256. Use BouncyCastleDigester instead.",
        err.to_string()
    );
    let mut f = CommonsDigesterFactory::new();
    assert!(
        f.set_digests(vec![DigestDef::new(Algorithm::Sha3_512)])
            .is_err()
    );
    assert_eq!(Algorithm::Md5, f.get_digests()[0].get_algorithm().unwrap());
}
