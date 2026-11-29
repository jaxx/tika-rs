// SPDX-License-Identifier: Apache-2.0

//! `HashedNgramEncodingDetector`: the statistical stage of
//! `MojibusterEncodingDetector`. Runs the bundled [`HashedNgramModel`] and
//! turns its logits into margin-gated statistical candidates.
//!
//! Confidence is not softmax (it saturates on out-of-distribution input):
//! top-1 gets 1.0, and a runner-up within [`MARGIN_LOGITS`] of it gets
//! `1 - gap / MARGIN_LOGITS`; anything further away is not emitted.
//!
//! The `binary` class is not a charset. When it is the top class no
//! candidate is emitted; otherwise it is skipped. A probe that is
//! [text-like UTF-8](is_text_like_utf8) is never binary: the class is
//! dropped and the other classes rank as if it had never won.

use std::io;
use std::sync::LazyLock;

use tika_core::detect::{EncodingResult, ResultType};
use tika_core::java::nio::charset::Charset;

use crate::hashed_ngram_model::HashedNgramModel;

/// `DEFAULT_MODEL_RESOURCE`'s bytes: the bundled `hashed-ngram.hng`.
pub const DEFAULT_MODEL: &[u8] = include_bytes!("hashed-ngram.hng");

/// The bundled model's `hashed-ngram.hng.provenance`.
pub const DEFAULT_MODEL_PROVENANCE: &str = include_str!("hashed-ngram.hng.provenance");

/// Logit gap at which a runner-up stops being a candidate.
pub const MARGIN_LOGITS: f32 = 1.0;

pub const DEFAULT_TOP_K: usize = 5;

pub const BINARY_LABEL: &str = "binary";

/// The bundled model, read once.
static DEFAULT: LazyLock<HashedNgramModel> =
    LazyLock::new(|| HashedNgramModel::from_bytes(DEFAULT_MODEL).expect("the bundled model reads"));

/// `loadDefaultModel()`: the bundled model, shared (Java reads a new copy
/// per call).
pub fn default_model() -> &'static HashedNgramModel {
    &DEFAULT
}

#[derive(Debug)]
pub struct HashedNgramEncodingDetector {
    model: &'static HashedNgramModel,
    /// the distinct charsets the model can emit, in first-label order
    charsets: Vec<Charset>,
    /// model class index to `charsets` index, or `None` for `binary`
    class_to_charset: Vec<Option<usize>>,
    /// the `binary` class, if any
    binary_class: Option<usize>,
}

impl HashedNgramEncodingDetector {
    /// `new HashedNgramEncodingDetector()`: over the bundled model.
    pub fn new() -> io::Result<Self> {
        Self::with_model(default_model())
    }

    /// `new HashedNgramEncodingDetector(model)`: an error when a label is
    /// not a charset, or there is more than one `binary` class.
    pub fn with_model(model: &'static HashedNgramModel) -> io::Result<Self> {
        let labels = model.labels();
        let mut class_to_charset = Vec::with_capacity(labels.len());
        let mut charsets: Vec<Charset> = Vec::new();
        let mut binary = 0;
        let mut binary_class = None;
        for (c, label) in labels.iter().enumerate() {
            if label == BINARY_LABEL {
                class_to_charset.push(None);
                binary += 1;
                binary_class = Some(c);
                continue;
            }
            let charset = Charset::for_name(to_java_charset_name(label)).map_err(|e| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("model label \"{label}\" is not a charset: {e}"),
                )
            })?;
            let idx = match charsets.iter().position(|&x| x == charset) {
                Some(i) => i,
                None => {
                    charsets.push(charset);
                    charsets.len() - 1
                }
            };
            class_to_charset.push(Some(idx));
        }
        if binary > 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "model has more than one binary class",
            ));
        }
        Ok(HashedNgramEncodingDetector {
            model,
            charsets,
            class_to_charset,
            binary_class,
        })
    }

    /// `getModel()`.
    pub fn model(&self) -> &'static HashedNgramModel {
        self.model
    }

    /// Ranked candidates for `probe`; empty when the model abstains (no
    /// non-text byte) or its top class is `binary` and the probe is not
    /// [text-like UTF-8](is_text_like_utf8).
    pub fn detect(&self, probe: &[u8]) -> Vec<EncodingResult> {
        if probe.is_empty() {
            return Vec::new();
        }
        let mut logits = vec![0f32; self.model.num_classes()];
        if !self.model.logits(probe, 0, probe.len(), &mut logits) {
            return Vec::new();
        }
        let Some(mut top) = argmax(&logits, None) else {
            return Vec::new();
        };
        if Some(top) == self.binary_class {
            if !is_text_like_utf8(probe) {
                return Vec::new();
            }
            match argmax(&logits, self.binary_class) {
                Some(t) => top = t,
                None => return Vec::new(),
            }
        }
        // merged labels (IBM420-ltr / -rtl) score, and are labelled, as
        // their best member
        let mut best = vec![f32::NEG_INFINITY; self.charsets.len()];
        let mut best_class = vec![0usize; self.charsets.len()];
        for (c, &l) in logits.iter().enumerate() {
            if let Some(k) = self.class_to_charset[c]
                && l > best[k]
            {
                best[k] = l;
                best_class[k] = c;
            }
        }
        let top1 = logits[top];
        let labels = self.model.labels();
        let mut out = Vec::with_capacity(DEFAULT_TOP_K);
        for rank in 0..DEFAULT_TOP_K {
            let mut pick: Option<usize> = None;
            for k in 0..best.len() {
                if best[k] != f32::NEG_INFINITY && pick.is_none_or(|p| best[k] > best[p]) {
                    pick = Some(k);
                }
            }
            let Some(pick) = pick else { break };
            let gap = top1 - best[pick];
            if rank > 0 && gap >= MARGIN_LOGITS {
                break;
            }
            best[pick] = f32::NEG_INFINITY;
            let conf = if rank == 0 {
                1.0
            } else {
                1.0 - gap / MARGIN_LOGITS
            };
            out.push(EncodingResult::with_type(
                self.charsets[pick],
                conf,
                Some(&labels[best_class[pick]]),
                ResultType::Statistical,
            ));
        }
        out
    }
}

fn argmax(logits: &[f32], skip: Option<usize>) -> Option<usize> {
    let mut top: Option<usize> = None;
    for (c, &l) in logits.iter().enumerate() {
        if Some(c) != skip && top.is_none_or(|t| l > logits[t]) {
            top = Some(c);
        }
    }
    top
}

/// `isTextLikeUtf8`: strict UTF-8 (no overlongs, surrogates or code
/// points above U+10FFFF), where the last sequence may be cut short if its
/// bytes so far are a valid prefix, with no NUL and no C0 control other
/// than TAB, LF, FF, CR and ESC.
pub fn is_text_like_utf8(probe: &[u8]) -> bool {
    let n = probe.len();
    let mut i = 0;
    while i < n {
        let b = probe[i];
        if b < 0x80 {
            if b < 0x20 && !matches!(b, b'\t' | b'\n' | 0x0C | b'\r' | 0x1B) {
                return false;
            }
            i += 1;
            continue;
        }
        let mut lo = 0x80;
        let mut hi = 0xBF;
        let len = match b {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => {
                if b == 0xE0 {
                    lo = 0xA0;
                } else if b == 0xED {
                    hi = 0x9F;
                }
                3
            }
            0xF0..=0xF4 => {
                if b == 0xF0 {
                    lo = 0x90;
                } else if b == 0xF4 {
                    hi = 0x8F;
                }
                4
            }
            _ => return false,
        };
        for k in 1..len {
            if i + k >= n {
                return true;
            }
            let c = probe[i + k];
            if c < lo || c > hi {
                return false;
            }
            lo = 0x80;
            hi = 0xBF;
        }
        i += len;
    }
    true
}

/// `toJavaCharsetName`: the training labels that are not Java charset
/// names.
pub fn to_java_charset_name(label: &str) -> &str {
    match label {
        "IBM420-ltr" | "IBM420-rtl" => "IBM420",
        "IBM424-ltr" | "IBM424-rtl" => "IBM424",
        "x-mac-cyrillic" => "x-MacCyrillic",
        "windows-874" => "x-windows-874",
        _ => label,
    }
}
