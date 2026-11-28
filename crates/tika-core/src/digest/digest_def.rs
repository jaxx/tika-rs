// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.digest.DigestDef`.

use crate::metadata::tika_core_properties::{NAMESPACE_PREFIX_DELIMITER, TIKA_META_PREFIX};

/// `DigestDef.Algorithm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Algorithm {
    Md2,
    Md5,
    Sha1,
    Sha256,
    Sha384,
    Sha512,
    Sha3_256,
    Sha3_384,
    Sha3_512,
}

impl Algorithm {
    /// `values()`.
    pub const VALUES: [Algorithm; 9] = [
        Algorithm::Md2,
        Algorithm::Md5,
        Algorithm::Sha1,
        Algorithm::Sha256,
        Algorithm::Sha384,
        Algorithm::Sha512,
        Algorithm::Sha3_256,
        Algorithm::Sha3_384,
        Algorithm::Sha3_512,
    ];

    /// `getJavaName()`: the `MessageDigest` name.
    pub fn get_java_name(self) -> &'static str {
        match self {
            Algorithm::Md2 => "MD2",
            Algorithm::Md5 => "MD5",
            Algorithm::Sha1 => "SHA-1",
            Algorithm::Sha256 => "SHA-256",
            Algorithm::Sha384 => "SHA-384",
            Algorithm::Sha512 => "SHA-512",
            Algorithm::Sha3_256 => "SHA3-256",
            Algorithm::Sha3_384 => "SHA3-384",
            Algorithm::Sha3_512 => "SHA3-512",
        }
    }

    /// `name()`: the Java constant.
    pub fn name(self) -> &'static str {
        match self {
            Algorithm::Md2 => "MD2",
            Algorithm::Md5 => "MD5",
            Algorithm::Sha1 => "SHA1",
            Algorithm::Sha256 => "SHA256",
            Algorithm::Sha384 => "SHA384",
            Algorithm::Sha512 => "SHA512",
            Algorithm::Sha3_256 => "SHA3_256",
            Algorithm::Sha3_384 => "SHA3_384",
            Algorithm::Sha3_512 => "SHA3_512",
        }
    }

    /// `valueOf(name)`: by constant name, exactly.
    pub fn value_of(name: &str) -> Option<Algorithm> {
        Self::VALUES.into_iter().find(|a| a.name() == name)
    }
}

/// `DigestDef.Encoding`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Encoding {
    #[default]
    Hex,
    Base32,
    Base64,
}

impl Encoding {
    /// `values()`.
    pub const VALUES: [Encoding; 3] = [Encoding::Hex, Encoding::Base32, Encoding::Base64];

    /// `name()`.
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Hex => "HEX",
            Encoding::Base32 => "BASE32",
            Encoding::Base64 => "BASE64",
        }
    }

    /// `valueOf(name)`.
    pub fn value_of(name: &str) -> Option<Encoding> {
        Self::VALUES.into_iter().find(|e| e.name() == name)
    }
}

/// `DigestDef`: a digest algorithm and the encoding of its value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct DigestDef {
    algorithm: Option<Algorithm>,
    encoding: Encoding,
}

impl DigestDef {
    /// `new DigestDef(algorithm)`: hex.
    pub fn new(algorithm: Algorithm) -> Self {
        Self::with_encoding(algorithm, Encoding::Hex)
    }

    /// `new DigestDef(algorithm, encoding)`.
    pub fn with_encoding(algorithm: Algorithm, encoding: Encoding) -> Self {
        DigestDef {
            algorithm: Some(algorithm),
            encoding,
        }
    }

    /// `getAlgorithm()`; `None` for `new DigestDef()` until set.
    pub fn get_algorithm(&self) -> Option<Algorithm> {
        self.algorithm
    }

    pub fn set_algorithm(&mut self, algorithm: Option<Algorithm>) {
        self.algorithm = algorithm;
    }

    pub fn get_encoding(&self) -> Encoding {
        self.encoding
    }

    pub fn set_encoding(&mut self, encoding: Encoding) {
        self.encoding = encoding;
    }

    /// `metadataKey()`: `tk:digest:<java name>`, plus `:<ENCODING>` when
    /// not hex. Panics without an algorithm (Java's
    /// `NullPointerException`).
    pub fn metadata_key(&self) -> String {
        let algorithm = self
            .algorithm
            .expect("Cannot invoke \"DigestDef$Algorithm.getJavaName()\": algorithm is null");
        let mut sb = format!(
            "{TIKA_META_PREFIX}digest{NAMESPACE_PREFIX_DELIMITER}{}",
            algorithm.get_java_name()
        );
        if self.encoding != Encoding::Hex {
            sb.push(':');
            sb.push_str(self.encoding.name());
        }
        sb
    }
}
