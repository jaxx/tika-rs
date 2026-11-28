// SPDX-License-Identifier: Apache-2.0

//! `InputStreamDigesterTest`, plus `DigestDef` and the JDK message
//! digests behind the digester.

mod common;

use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::panic_msg;
use tika_core::digest::{Algorithm, DigestDef, Digester, Encoding, InputStreamDigester};
use tika_core::io::{TemporaryResources, TikaInputStream};
use tika_core::java::io::ByteArrayInputStream;
use tika_core::java::security::MessageDigest;
use tika_core::metadata::{Metadata, Property, http_headers};
use tika_core::parser::ParseContext;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// Java: InputStreamDigesterTest#testReservedDigestKeySurvivesGuard
// (Java encodes in Base64; the encoding does not matter here)
#[test]
fn test_reserved_digest_key_survives_guard() {
    let key = "tk:digest:SHA256";
    let digester = InputStreamDigester::new("SHA256", key, Arc::new(hex));
    let mut metadata = Metadata::new();
    let mut tis = TikaInputStream::from_bytes(b"hello world".to_vec());
    digester
        .digest(&mut tis, &mut metadata, &ParseContext::new())
        .unwrap();
    assert!(
        metadata.get(key).is_some(),
        "trusted digest write must survive the reserved-key guard"
    );
    assert!(
        Property::get(key).is_some(),
        "digest key must be registered as a Property"
    );
}

// Java: InputStreamDigesterTest#testDigestOfAReopenableSourceDoesNotForceASecondOpen
#[test]
fn test_digest_of_a_reopenable_source_does_not_force_a_second_open() {
    let content: Vec<u8> = (0..64 * 1024).map(|i| (i * 31 + 7) as u8).collect();
    let opens = Arc::new(AtomicUsize::new(0));
    let mut metadata = Metadata::new();
    metadata.set(
        &http_headers::CONTENT_LENGTH,
        content.len().to_string().as_str(),
    );
    let digester = InputStreamDigester::new("SHA256", "tk:digest:SHA256", Arc::new(hex));
    let tmp = TemporaryResources::new();
    {
        let (opens, raw) = (Arc::clone(&opens), content.clone());
        let mut tis = TikaInputStream::from_opener(
            move || {
                opens.fetch_add(1, Ordering::SeqCst);
                Ok(ByteArrayInputStream::new(raw.clone()))
            },
            Some(tmp.clone()),
            Some(&metadata),
        );
        digester
            .digest(&mut tis, &mut metadata, &ParseContext::new())
            .unwrap();
        assert!(metadata.get("tk:digest:SHA256").is_some());
        // the parse that follows the digest
        let mut parsed = Vec::new();
        tis.read_to_end(&mut parsed).unwrap();
        assert_eq!(content, parsed);
    }
    tmp.close().unwrap();
    assert_eq!(
        1,
        opens.load(Ordering::SeqCst),
        "digest plus parse must open the source once"
    );
}

#[test]
fn content_length_is_set_only_when_missing_and_an_odd_key_is_plain() {
    let digester = InputStreamDigester::new("md5", "my-md5", Arc::new(hex));
    let mut metadata = Metadata::new();
    metadata.set(&http_headers::CONTENT_LENGTH, "999");
    let mut tis = TikaInputStream::from_bytes(b"abc".to_vec());
    digester
        .digest(&mut tis, &mut metadata, &ParseContext::new())
        .unwrap();
    assert_eq!(
        Some("900150983cd24fb0d6963f7d28e17f72"),
        metadata.get("my-md5")
    );
    assert_eq!(Some("999"), metadata.get(&http_headers::CONTENT_LENGTH));
    assert_eq!(0, tis.get_position(), "rewound");

    let bogus = InputStreamDigester::new("SHA3_256", "tk:digest:x", Arc::new(hex));
    let msg = panic_msg(|| {
        bogus.digest(
            &mut TikaInputStream::from_bytes(Vec::new()),
            &mut Metadata::new(),
            &ParseContext::new(),
        )
    });
    assert_eq!(
        "java.security.NoSuchAlgorithmException: SHA3_256 MessageDigest not available",
        msg
    );
}

#[test]
fn digest_def_metadata_keys() {
    assert_eq!(
        "tk:digest:MD5",
        DigestDef::new(Algorithm::Md5).metadata_key()
    );
    assert_eq!(
        "tk:digest:SHA-256:BASE32",
        DigestDef::with_encoding(Algorithm::Sha256, Encoding::Base32).metadata_key()
    );
    assert_eq!(
        "tk:digest:SHA3-512:BASE64",
        DigestDef::with_encoding(Algorithm::Sha3_512, Encoding::Base64).metadata_key()
    );
    let mut def = DigestDef::default();
    assert_eq!(None, def.get_algorithm());
    assert_eq!(Encoding::Hex, def.get_encoding());
    def.set_algorithm(Algorithm::value_of("SHA1"));
    assert_eq!("tk:digest:SHA-1", def.metadata_key());
    assert_eq!(None, Algorithm::value_of("SHA-1"), "by constant name");
    assert_eq!(Some(Encoding::Base32), Encoding::value_of("BASE32"));
    // every algorithm's Java name is a JDK message digest
    for a in Algorithm::VALUES {
        assert!(
            MessageDigest::get_instance(a.get_java_name()).is_ok(),
            "{a:?}"
        );
    }
}

/// Known answers for "abc", as the JDK computes them.
#[test]
fn message_digest_known_answers() {
    let cases = [
        ("MD2", "da853b0d3f88d99b30283a69e6ded6bb"),
        ("md5", "900150983cd24fb0d6963f7d28e17f72"),
        ("SHA", "a9993e364706816aba3e25717850c26c9cd0d89d"),
        (
            "SHA-224",
            "23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7",
        ),
        (
            "OID.2.16.840.1.101.3.4.2.1",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            "SHA512/256",
            "53048e2681941ef99b2e29b76b4c7dabe4c2d0c634fc6d46e0e2f13107e7af23",
        ),
        (
            "SHA3-256",
            "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532",
        ),
        (
            "SHAKE128",
            "5881092dd818bf5cf8a3ddb793fbcba74097d5c526a6d35f97b83351940f2cc8",
        ),
        (
            "SHAKE256",
            "483366601360a8771c6863080cc4114d8db44530f8f1e1ee4f94ea37e78b5739d5a15bef186a5386c75744c0527e1faa9f8726e462a12a4feb06bd8801e751e4",
        ),
    ];
    for (name, expected) in cases {
        let mut d = MessageDigest::get_instance(name).unwrap();
        assert_eq!(name, d.get_algorithm());
        d.update(b"a");
        d.update(b"bc");
        assert_eq!(expected, hex(&d.digest()), "{name}");
    }
    assert_eq!(15, MessageDigest::algorithms().count());
    assert_eq!(
        "SHA3_256 MessageDigest not available",
        MessageDigest::get_instance("SHA3_256")
            .unwrap_err()
            .to_string()
    );
}
