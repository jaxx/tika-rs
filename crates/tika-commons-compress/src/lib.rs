// SPDX-License-Identifier: Apache-2.0

//! The parts of Apache Commons Compress 1.28.0 that Tika's parsers and
//! detectors use, ported to keep its observable behaviour: which formats
//! `ArchiveStreamFactory.detect` and `CompressorStreamFactory.detect` name,
//! and how `ZipFile` and `ZipArchiveInputStream` read an archive (what
//! opens, entry names and order, where a damaged archive stops).
//!
//! Java's checked exceptions are `std::io::Error`s; an
//! `UnsupportedZipFeatureException` is carried inside one (see
//! [`archivers::zip::unsupported_feature`]), an `EOFException` is
//! [`std::io::ErrorKind::UnexpectedEof`].

pub mod archivers;
pub mod compressors;
mod utils;
