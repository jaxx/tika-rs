// SPDX-License-Identifier: Apache-2.0

//! Port of Java's `tika-parser-digest-commons` module
//! (`org.apache.tika.parser.digestutils`): `CommonsDigester` and its
//! factory, digesting with the JDK's `MessageDigest` and encoding as
//! commons-codec does. The `BouncyCastleDigester` pair (SHA-3) is not
//! ported.

use std::fmt;
use std::io;
use std::sync::Arc;

use tika_core::digest::{
    Algorithm, CompositeDigester, DigestDef, Digester, DigesterFactory, Encoder, Encoding,
    InputStreamDigester,
};
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::parser::ParseContext;

/// Java's `UnsupportedOperationException` from `CommonsDigester`: an
/// algorithm commons-codec's digesters leave to Bouncy Castle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedAlgorithm(pub Algorithm);

impl fmt::Display for UnsupportedAlgorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "CommonsDigester does not support {}. Use BouncyCastleDigester instead.",
            self.0.name()
        )
    }
}

impl std::error::Error for UnsupportedAlgorithm {}

/// `checkSupported`.
fn check_supported(algorithm: Algorithm) -> Result<(), UnsupportedAlgorithm> {
    match algorithm {
        Algorithm::Sha3_256 | Algorithm::Sha3_384 | Algorithm::Sha3_512 => {
            Err(UnsupportedAlgorithm(algorithm))
        }
        _ => Ok(()),
    }
}

/// commons-codec `Hex.encodeHexString`: lower case.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Encodes `bytes` in groups of `bits` per character with RFC 4648
/// padding, as commons-codec's `BaseNCodec.encodeToString` does with no
/// line length.
fn base_n(bytes: &[u8], alphabet: &[u8], bits: u32, block: usize) -> String {
    let mut out = String::new();
    let mut acc: u64 = 0;
    let mut n: u32 = 0;
    for &b in bytes {
        acc = (acc << 8) | u64::from(b);
        n += 8;
        while n >= bits {
            n -= bits;
            out.push(char::from(
                alphabet[((acc >> n) & ((1 << bits) - 1)) as usize],
            ));
        }
    }
    if n > 0 {
        out.push(char::from(
            alphabet[((acc << (bits - n)) & ((1 << bits) - 1)) as usize],
        ));
    }
    while !out.len().is_multiple_of(block) {
        out.push('=');
    }
    out
}

/// commons-codec `new Base32().encodeToString`.
fn base32(bytes: &[u8]) -> String {
    base_n(bytes, b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567", 5, 8)
}

/// commons-codec `new Base64().encodeToString`: standard alphabet, padded,
/// unchunked.
fn base64(bytes: &[u8]) -> String {
    base_n(
        bytes,
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
        6,
        4,
    )
}

/// `getEncoder`.
fn encoder(encoding: Encoding) -> Arc<dyn Encoder> {
    match encoding {
        Encoding::Hex => Arc::new(hex),
        Encoding::Base32 => Arc::new(base32),
        Encoding::Base64 => Arc::new(base64),
    }
}

/// `CommonsDigester`: a [`CompositeDigester`] of one
/// [`InputStreamDigester`] per definition.
pub struct CommonsDigester(CompositeDigester);

impl fmt::Debug for CommonsDigester {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommonsDigester").finish_non_exhaustive()
    }
}

impl CommonsDigester {
    /// `new CommonsDigester(digests)`. A definition without an algorithm
    /// is Java's `NullPointerException`: a panic.
    pub fn new(digests: &[DigestDef]) -> Result<Self, UnsupportedAlgorithm> {
        let mut digesters: Vec<Box<dyn Digester>> = Vec::with_capacity(digests.len());
        for def in digests {
            let algorithm = def.get_algorithm().expect("a digest algorithm");
            check_supported(algorithm)?;
            digesters.push(Box::new(InputStreamDigester::new(
                algorithm.get_java_name(),
                &def.metadata_key(),
                encoder(def.get_encoding()),
            )));
        }
        Ok(CommonsDigester(CompositeDigester::new(digesters)))
    }

    /// `new CommonsDigester(algorithms...)`: each in hex.
    pub fn with_algorithms(algorithms: &[Algorithm]) -> Result<Self, UnsupportedAlgorithm> {
        let defs: Vec<DigestDef> = algorithms
            .iter()
            .map(|a| DigestDef::with_encoding(*a, Encoding::Hex))
            .collect();
        Self::new(&defs)
    }
}

impl Digester for CommonsDigester {
    fn digest(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<()> {
        self.0.digest(tis, metadata, context)
    }
}

/// `CommonsDigesterFactory`: MD5 by default.
///
/// Java checks the algorithms when it builds a digester for a document;
/// here [`set_digests`](Self::set_digests) checks them, so
/// [`build`](DigesterFactory::build) cannot fail.
#[derive(Debug, Clone)]
pub struct CommonsDigesterFactory {
    digests: Vec<DigestDef>,
    skip_container_document_digest: bool,
}

impl Default for CommonsDigesterFactory {
    fn default() -> Self {
        Self::new()
    }
}

impl CommonsDigesterFactory {
    pub fn new() -> Self {
        CommonsDigesterFactory {
            digests: vec![DigestDef::new(Algorithm::Md5)],
            skip_container_document_digest: false,
        }
    }

    pub fn get_digests(&self) -> &[DigestDef] {
        &self.digests
    }

    pub fn set_digests(&mut self, digests: Vec<DigestDef>) -> Result<(), UnsupportedAlgorithm> {
        for def in &digests {
            if let Some(a) = def.get_algorithm() {
                check_supported(a)?;
            }
        }
        self.digests = digests;
        Ok(())
    }

    pub fn set_skip_container_document_digest(&mut self, skip: bool) {
        self.skip_container_document_digest = skip;
    }
}

impl DigesterFactory for CommonsDigesterFactory {
    fn build(&self) -> Box<dyn Digester> {
        Box::new(CommonsDigester::new(&self.digests).expect("checked by set_digests"))
    }

    fn is_skip_container_document_digest(&self) -> bool {
        self.skip_container_document_digest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_n_matches_rfc_4648() {
        // RFC 4648 section 10
        for (input, b32, b64) in [
            ("", "", ""),
            ("f", "MY======", "Zg=="),
            ("fo", "MZXQ====", "Zm8="),
            ("foo", "MZXW6===", "Zm9v"),
            ("foob", "MZXW6YQ=", "Zm9vYg=="),
            ("fooba", "MZXW6YTB", "Zm9vYmE="),
            ("foobar", "MZXW6YTBOI======", "Zm9vYmFy"),
        ] {
            assert_eq!(b32, base32(input.as_bytes()), "{input}");
            assert_eq!(b64, base64(input.as_bytes()), "{input}");
        }
        assert_eq!("00ff10", hex(&[0, 255, 16]));
    }
}
