// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.EncodingDetector`,
//! `MetaEncodingDetector` and `EncodingResult`.

use std::fmt;
use std::io;

use crate::detect::charset_supersets;
use crate::io::TikaInputStream;
use crate::java::java_format_fixed;
use crate::java::nio::charset::Charset;
use crate::metadata::Metadata;
use crate::parser::ParseContext;

/// `EncodingResult.ResultType`: the nature of the evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResultType {
    /// The document declared its encoding (HTML `<meta charset>`). A BOM
    /// is not a declaration.
    Declarative,
    /// Proven by byte grammar (ISO-2022 escapes, UTF-8 validation).
    Structural,
    /// Inferred by a statistical model; the confidence ranks candidates.
    Statistical,
}

impl fmt::Display for ResultType {
    /// The Java constant's name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ResultType::Declarative => "DECLARATIVE",
            ResultType::Structural => "STRUCTURAL",
            ResultType::Statistical => "STATISTICAL",
        })
    }
}

/// `EncodingResult`: a charset, a confidence in `[0, 1]`, the detector's
/// own label and the kind of evidence.
#[derive(Debug, Clone, PartialEq)]
pub struct EncodingResult {
    charset: Charset,
    confidence: f32,
    label: String,
    result_type: ResultType,
}

impl EncodingResult {
    /// `new EncodingResult(charset, confidence)`: a statistical result.
    pub fn new(charset: Charset, confidence: f32) -> Self {
        Self::with_type(charset, confidence, None, ResultType::Statistical)
    }

    /// `new EncodingResult(charset, confidence, label)`: statistical; a
    /// `None` label is the charset's name.
    pub fn with_label(charset: Charset, confidence: f32, label: Option<&str>) -> Self {
        Self::with_type(charset, confidence, label, ResultType::Statistical)
    }

    /// `new EncodingResult(charset, confidence, label, resultType)`; the
    /// confidence is clamped to `[0, 1]`.
    pub fn with_type(
        charset: Charset,
        confidence: f32,
        label: Option<&str>,
        result_type: ResultType,
    ) -> Self {
        EncodingResult {
            charset,
            // Math.max(0f, Math.min(1f, confidence)): NaN stays NaN
            confidence: if confidence.is_nan() {
                confidence
            } else {
                confidence.clamp(0.0, 1.0)
            },
            label: label.map_or_else(|| charset.name().to_string(), str::to_string),
            result_type,
        }
    }

    /// The charset to report (Content-Type, detected encoding).
    pub fn get_charset(&self) -> Charset {
        self.charset
    }

    /// The charset to decode with: the charset's superset if it has one
    /// (`CharsetSupersets.decodeAs`).
    pub fn get_decode_as(&self) -> Charset {
        charset_supersets::decode_as(self.charset)
    }

    pub fn get_confidence(&self) -> f32 {
        self.confidence
    }

    pub fn get_result_type(&self) -> ResultType {
        self.result_type
    }

    /// The detector's own label (e.g. `IBM420-ltr`), usually the
    /// charset's name.
    pub fn get_label(&self) -> &str {
        &self.label
    }
}

impl fmt::Display for EncodingResult {
    /// `toString()`: `label(charset)@0.90[STATISTICAL]`, the charset in
    /// parentheses only when the label differs.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cs = self.charset.name();
        if self.label == cs {
            f.write_str(cs)?;
        } else {
            write!(f, "{}({cs})", self.label)?;
        }
        write!(
            f,
            "@{}[{}]",
            java_format_fixed(f64::from(self.confidence), 2),
            self.result_type
        )
    }
}

/// `EncodingDetector`: ranked candidate charsets for a text document,
/// best first; empty for no opinion.
///
/// `tis` is `None` for Java's `null` stream. A detector that reads must
/// leave the stream where it found it (`mark`/`reset`). Detectors are
/// shared across threads.
pub trait EncodingDetector: fmt::Debug + Send + Sync {
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>>;

    /// Java `getClass().getName()`: excludes detectors by class.
    fn class_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }

    /// `instanceof MetaEncodingDetector`: an arbiter among the candidates
    /// the other detectors of a [`CompositeEncodingDetector`] found, rather
    /// than a detector of its own.
    ///
    /// [`CompositeEncodingDetector`]: crate::detect::CompositeEncodingDetector
    fn is_meta(&self) -> bool {
        false
    }
}

/// `getClass().getSimpleName()` from a [`class_name`](EncodingDetector::class_name):
/// what follows the last `.` or `::`.
pub fn simple_name(class_name: &str) -> &str {
    let after_colons = class_name.rsplit("::").next().unwrap_or(class_name);
    after_colons.rsplit('.').next().unwrap_or(after_colons)
}

/// A lambda as an encoding detector (Java tests write them inline).
pub struct FnEncodingDetector<F>(pub F);

impl<F> fmt::Debug for FnEncodingDetector<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FnEncodingDetector")
    }
}

impl<F> EncodingDetector for FnEncodingDetector<F>
where
    F: Fn(
            Option<&mut TikaInputStream>,
            &mut Metadata,
            &mut ParseContext,
        ) -> io::Result<Vec<EncodingResult>>
        + Send
        + Sync,
{
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        context: &mut ParseContext,
    ) -> io::Result<Vec<EncodingResult>> {
        (self.0)(tis, metadata, context)
    }
}
