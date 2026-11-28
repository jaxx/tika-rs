// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.digest.Encoder`.

/// `Encoder`: turns a digest into its string form (hex, base32, ...).
/// A closure `Fn(&[u8]) -> String` is one, as a Java lambda is.
pub trait Encoder: Send + Sync {
    /// `encode(bytes)`.
    fn encode(&self, bytes: &[u8]) -> String;
}

impl<F: Fn(&[u8]) -> String + Send + Sync> Encoder for F {
    fn encode(&self, bytes: &[u8]) -> String {
        self(bytes)
    }
}
