// SPDX-License-Identifier: Apache-2.0

//! `java.security.MessageDigest`, as the JDK 21 `SUN` provider offers it:
//! the same algorithms under the same names and aliases (OIDs included),
//! looked up ignoring ASCII case. The other default providers have no
//! message digests.

use std::fmt;

use md2::Md2;
use md5::Md5;
use sha1::Sha1;
use sha2::{Sha224, Sha256, Sha384, Sha512, Sha512_224, Sha512_256};
use sha3::{Sha3_224, Sha3_256, Sha3_384, Sha3_512, Shake128, Shake256};

/// The `SUN` provider's message digests: the standard name, then its
/// aliases.
const ALGORITHMS: &[(&str, &[&str])] = &[
    ("MD2", &["1.2.840.113549.2.2", "OID.1.2.840.113549.2.2"]),
    ("MD5", &["1.2.840.113549.2.5", "OID.1.2.840.113549.2.5"]),
    (
        "SHA-1",
        &["SHA", "SHA1", "1.3.14.3.2.26", "OID.1.3.14.3.2.26"],
    ),
    (
        "SHA-224",
        &[
            "SHA224",
            "2.16.840.1.101.3.4.2.4",
            "OID.2.16.840.1.101.3.4.2.4",
        ],
    ),
    (
        "SHA-256",
        &[
            "SHA256",
            "2.16.840.1.101.3.4.2.1",
            "OID.2.16.840.1.101.3.4.2.1",
        ],
    ),
    (
        "SHA-384",
        &[
            "SHA384",
            "2.16.840.1.101.3.4.2.2",
            "OID.2.16.840.1.101.3.4.2.2",
        ],
    ),
    (
        "SHA-512",
        &[
            "SHA512",
            "2.16.840.1.101.3.4.2.3",
            "OID.2.16.840.1.101.3.4.2.3",
        ],
    ),
    (
        "SHA-512/224",
        &[
            "SHA512/224",
            "2.16.840.1.101.3.4.2.5",
            "OID.2.16.840.1.101.3.4.2.5",
        ],
    ),
    (
        "SHA-512/256",
        &[
            "SHA512/256",
            "2.16.840.1.101.3.4.2.6",
            "OID.2.16.840.1.101.3.4.2.6",
        ],
    ),
    (
        "SHA3-224",
        &["2.16.840.1.101.3.4.2.7", "OID.2.16.840.1.101.3.4.2.7"],
    ),
    (
        "SHA3-256",
        &["2.16.840.1.101.3.4.2.8", "OID.2.16.840.1.101.3.4.2.8"],
    ),
    (
        "SHA3-384",
        &["2.16.840.1.101.3.4.2.9", "OID.2.16.840.1.101.3.4.2.9"],
    ),
    (
        "SHA3-512",
        &["2.16.840.1.101.3.4.2.10", "OID.2.16.840.1.101.3.4.2.10"],
    ),
    (
        "SHAKE128-256",
        &[
            "SHAKE128",
            "2.16.840.1.101.3.4.2.11",
            "OID.2.16.840.1.101.3.4.2.11",
        ],
    ),
    (
        "SHAKE256-512",
        &[
            "SHAKE256",
            "2.16.840.1.101.3.4.2.12",
            "OID.2.16.840.1.101.3.4.2.12",
        ],
    ),
];

enum State {
    Md2(Md2),
    Md5(Md5),
    Sha1(Sha1),
    Sha224(Sha224),
    Sha256(Sha256),
    Sha384(Sha384),
    Sha512(Sha512),
    Sha512_224(Sha512_224),
    Sha512_256(Sha512_256),
    Sha3_224(Sha3_224),
    Sha3_256(Sha3_256),
    Sha3_384(Sha3_384),
    Sha3_512(Sha3_512),
    /// SHAKE128 read to 32 bytes
    Shake128(Shake128),
    /// SHAKE256 read to 64 bytes
    Shake256(Shake256),
}

/// `NoSuchAlgorithmException`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoSuchAlgorithmError(pub String);

impl fmt::Display for NoSuchAlgorithmError {
    /// Java's message.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} MessageDigest not available", self.0)
    }
}

impl std::error::Error for NoSuchAlgorithmError {}

/// `MessageDigest`: `update` with bytes, then `digest`.
pub struct MessageDigest {
    algorithm: String,
    state: State,
}

impl fmt::Debug for MessageDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MessageDigest({})", self.algorithm)
    }
}

/// The standard name for `name`, a standard name or alias.
fn standard_name(name: &str) -> Option<&'static str> {
    ALGORITHMS
        .iter()
        .find(|(standard, aliases)| {
            standard.eq_ignore_ascii_case(name)
                || aliases.iter().any(|a| a.eq_ignore_ascii_case(name))
        })
        .map(|(standard, _)| *standard)
}

impl MessageDigest {
    /// `MessageDigest.getInstance(algorithm)`.
    pub fn get_instance(algorithm: &str) -> Result<MessageDigest, NoSuchAlgorithmError> {
        let state = match standard_name(algorithm) {
            Some("MD2") => State::Md2(Md2::default()),
            Some("MD5") => State::Md5(Md5::default()),
            Some("SHA-1") => State::Sha1(Sha1::default()),
            Some("SHA-224") => State::Sha224(Sha224::default()),
            Some("SHA-256") => State::Sha256(Sha256::default()),
            Some("SHA-384") => State::Sha384(Sha384::default()),
            Some("SHA-512") => State::Sha512(Sha512::default()),
            Some("SHA-512/224") => State::Sha512_224(Sha512_224::default()),
            Some("SHA-512/256") => State::Sha512_256(Sha512_256::default()),
            Some("SHA3-224") => State::Sha3_224(Sha3_224::default()),
            Some("SHA3-256") => State::Sha3_256(Sha3_256::default()),
            Some("SHA3-384") => State::Sha3_384(Sha3_384::default()),
            Some("SHA3-512") => State::Sha3_512(Sha3_512::default()),
            Some("SHAKE128-256") => State::Shake128(Shake128::default()),
            Some("SHAKE256-512") => State::Shake256(Shake256::default()),
            _ => return Err(NoSuchAlgorithmError(algorithm.to_string())),
        };
        Ok(MessageDigest {
            algorithm: algorithm.to_string(),
            state,
        })
    }

    /// `getAlgorithm()`: the name it was asked for, as Java.
    pub fn get_algorithm(&self) -> &str {
        &self.algorithm
    }

    /// `update(input)`.
    pub fn update(&mut self, input: &[u8]) {
        use sha3::digest::Update;
        match &mut self.state {
            State::Md2(d) => md2::Digest::update(d, input),
            State::Md5(d) => md5::Digest::update(d, input),
            State::Sha1(d) => sha1::Digest::update(d, input),
            State::Sha224(d) => sha2::Digest::update(d, input),
            State::Sha256(d) => sha2::Digest::update(d, input),
            State::Sha384(d) => sha2::Digest::update(d, input),
            State::Sha512(d) => sha2::Digest::update(d, input),
            State::Sha512_224(d) => sha2::Digest::update(d, input),
            State::Sha512_256(d) => sha2::Digest::update(d, input),
            State::Sha3_224(d) => sha3::Digest::update(d, input),
            State::Sha3_256(d) => sha3::Digest::update(d, input),
            State::Sha3_384(d) => sha3::Digest::update(d, input),
            State::Sha3_512(d) => sha3::Digest::update(d, input),
            State::Shake128(d) => Update::update(d, input),
            State::Shake256(d) => Update::update(d, input),
        }
    }

    /// `digest()`: the hash of everything given to [`update`](Self::update).
    pub fn digest(self) -> Vec<u8> {
        use sha3::digest::{ExtendableOutput, XofReader};
        fn xof(reader: impl ExtendableOutput, len: usize) -> Vec<u8> {
            let mut out = vec![0; len];
            reader.finalize_xof().read(&mut out);
            out
        }
        match self.state {
            State::Md2(d) => md2::Digest::finalize(d).to_vec(),
            State::Md5(d) => md5::Digest::finalize(d).to_vec(),
            State::Sha1(d) => sha1::Digest::finalize(d).to_vec(),
            State::Sha224(d) => sha2::Digest::finalize(d).to_vec(),
            State::Sha256(d) => sha2::Digest::finalize(d).to_vec(),
            State::Sha384(d) => sha2::Digest::finalize(d).to_vec(),
            State::Sha512(d) => sha2::Digest::finalize(d).to_vec(),
            State::Sha512_224(d) => sha2::Digest::finalize(d).to_vec(),
            State::Sha512_256(d) => sha2::Digest::finalize(d).to_vec(),
            State::Sha3_224(d) => sha3::Digest::finalize(d).to_vec(),
            State::Sha3_256(d) => sha3::Digest::finalize(d).to_vec(),
            State::Sha3_384(d) => sha3::Digest::finalize(d).to_vec(),
            State::Sha3_512(d) => sha3::Digest::finalize(d).to_vec(),
            State::Shake128(d) => xof(d, 32),
            State::Shake256(d) => xof(d, 64),
        }
    }

    /// The standard names of the digests there are.
    pub fn algorithms() -> impl Iterator<Item = &'static str> {
        ALGORITHMS.iter().map(|(standard, _)| *standard)
    }
}
