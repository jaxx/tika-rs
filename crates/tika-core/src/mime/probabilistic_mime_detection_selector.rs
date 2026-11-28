// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.ProbabilisticMimeDetectionSelector`.

use std::cmp::Ordering;
use std::io;
use std::sync::Arc;

use crate::detect::Detector;
use crate::io::TikaInputStream;
use crate::java::io::InputStream;
use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::mime::{
    MediaType, MimeType, MimeTypes, MimeTypesHandle, OCTET_STREAM, RegistryRef, read_magic_header,
};
use crate::parser::ParseContext;

const DEFAULT_MAGIC_TRUST: f32 = 0.9;
const DEFAULT_META_TRUST: f32 = 0.8;
const DEFAULT_EXTENSION_TRUST: f32 = 0.8;

/// Combines the magic, resource-name and `Content-Type` answers by
/// Bayesian weighting instead of [`MimeTypes`]' fixed precedence.
///
/// Each method has a prior (`prior*FileType`), a trust (the probability it
/// names the type given that it is the type) and a negative trust (given
/// that it is not). Magic's later candidates are trusted less, by the
/// change rate 0.1 each. A best posterior under the threshold (0.5001 by
/// default) gives `application/octet-stream`.
#[derive(Debug, Clone)]
pub struct ProbabilisticMimeDetectionSelector {
    mime_types: MimeTypesHandle,
    root_media_type: MediaType,
    change_rate: f32,
    prior_magic_file_type: f32,
    prior_extension_file_type: f32,
    prior_meta_file_type: f32,
    magic_trust: f32,
    extension_trust: f32,
    meta_trust: f32,
    magic_neg: f32,
    extension_neg: f32,
    meta_neg: f32,
    threshold: f32,
}

impl Default for ProbabilisticMimeDetectionSelector {
    fn default() -> Self {
        Self::new()
    }
}

impl ProbabilisticMimeDetectionSelector {
    /// `new ProbabilisticMimeDetectionSelector()`: the default types and
    /// probabilities.
    pub fn new() -> Self {
        Self::build(
            MimeTypesHandle::Default(MimeTypes::get_default_mime_types()),
            None,
        )
    }

    /// `new ProbabilisticMimeDetectionSelector(builder)`: the default
    /// types.
    pub fn with_builder(builder: &Builder) -> Self {
        Self::build(
            MimeTypesHandle::Default(MimeTypes::get_default_mime_types()),
            Some(builder),
        )
    }

    /// `new ProbabilisticMimeDetectionSelector(mimeTypes)`.
    pub fn with_mime_types(mime_types: Arc<MimeTypes>) -> Self {
        Self::build(MimeTypesHandle::Own(mime_types), None)
    }

    /// `new ProbabilisticMimeDetectionSelector(mimeTypes, builder)`.
    pub fn with_mime_types_and_builder(
        mime_types: Arc<MimeTypes>,
        builder: Option<&Builder>,
    ) -> Self {
        Self::build(MimeTypesHandle::Own(mime_types), builder)
    }

    fn build(mime_types: MimeTypesHandle, builder: Option<&Builder>) -> Self {
        let mut s = ProbabilisticMimeDetectionSelector {
            mime_types,
            root_media_type: OCTET_STREAM.clone(),
            change_rate: 0.1,
            prior_magic_file_type: 0.5,
            prior_extension_file_type: 0.5,
            prior_meta_file_type: 0.5,
            magic_trust: DEFAULT_MAGIC_TRUST,
            extension_trust: DEFAULT_EXTENSION_TRUST,
            meta_trust: DEFAULT_META_TRUST,
            // the probability a method names the type when it is not
            // the type: 1 - its trust
            magic_neg: 1.0 - DEFAULT_MAGIC_TRUST,
            extension_neg: 1.0 - DEFAULT_EXTENSION_TRUST,
            meta_neg: 1.0 - DEFAULT_META_TRUST,
            threshold: 0.5001,
        };
        if let Some(b) = builder {
            // a builder value of 0 keeps the default
            let pick = |given: f32, default: f32| if given == 0.0 { default } else { given };
            s.prior_magic_file_type = pick(b.prior_magic_file_type, s.prior_magic_file_type);
            s.prior_extension_file_type =
                pick(b.prior_extension_file_type, s.prior_extension_file_type);
            s.prior_meta_file_type = pick(b.prior_meta_file_type, s.prior_meta_file_type);
            // Java quirk: a set magic trust takes the builder's
            // *extension_neg*
            s.magic_trust = if b.magic_trust == 0.0 {
                s.magic_trust
            } else {
                b.extension_neg
            };
            s.extension_trust = pick(b.extension_trust, s.extension_trust);
            s.meta_trust = pick(b.meta_trust, s.meta_trust);
            s.magic_neg = pick(b.magic_neg, s.magic_neg);
            s.extension_neg = pick(b.extension_neg, s.extension_neg);
            s.meta_neg = pick(b.meta_neg, s.meta_neg);
            s.threshold = pick(b.threshold, s.threshold);
        }
        s
    }

    /// `getMediaTypeRegistry()`.
    pub fn get_media_type_registry(&self) -> RegistryRef<'_> {
        self.mime_types.get_media_type_registry()
    }

    /// `applyProbilities(possibleTypes, extMimeType, metadataMimeType)`.
    /// `None` is Java's `null` best estimate, possible only with a
    /// threshold of 0.1 or less.
    fn apply_probabilities(
        &self,
        mut possible_types: Vec<Arc<MimeType>>,
        ext_mime_type: Option<Arc<MimeType>>,
        metadata_mime_type: Option<Arc<MimeType>>,
    ) -> Option<MediaType> {
        let root = &self.root_media_type;
        let mut extension_media_type = ext_mime_type.as_ref().map(|t| t.get_type().clone());
        let mut meta_media_type = metadata_mime_type.as_ref().map(|t| t.get_type().clone());
        let mut mag_trust = self.magic_trust;
        let mut mag_neg = self.magic_neg;
        let mut ext_trust = self.extension_trust;
        let mut ext_neg = self.extension_neg;
        let mut met_trust = self.meta_trust;
        let mut met_neg = self.meta_neg;

        // compareTo == 0: a root type means the method found nothing
        let is_root =
            |t: &Option<MediaType>| t.as_ref().is_none_or(|t| t.cmp(root) == Ordering::Equal);
        if is_root(&extension_media_type) {
            ext_trust = 1.0;
            ext_neg = 1.0;
        }
        if is_root(&meta_media_type) {
            met_trust = 1.0;
            met_neg = 1.0;
        }

        let mut max_prob = -1f32;
        let mut best_estimate = Some(root.clone());
        for (i, possible) in possible_types.iter_mut().enumerate() {
            let magictype = possible.get_type().clone();
            {
                let registry = self.mime_types.get_media_type_registry();
                if magictype == *root {
                    mag_trust = 1.0;
                    mag_neg = 1.0;
                } else {
                    // check if each identified type belongs to the same class
                    if let Some(ext) = &extension_media_type {
                        if *ext == magictype || registry.is_specialization_of(ext, &magictype) {
                            // use just this type
                            *possible = ext_mime_type.clone().expect("ext type");
                        } else if registry.is_specialization_of(&magictype, ext) {
                            extension_media_type = Some(magictype.clone());
                        }
                    }
                    if let Some(meta) = &meta_media_type {
                        if *meta == magictype || registry.is_specialization_of(meta, &magictype) {
                            *possible = metadata_mime_type.clone().expect("meta type");
                        } else if registry.is_specialization_of(&magictype, meta) {
                            meta_media_type = Some(magictype.clone());
                        }
                    }
                }
            }

            // the conditional probabilities for each method's prediction
            let mut results = [0f32; 3];
            let mut trust1 = [0f32; 3];
            let mut negtrust1 = [0f32; 3];
            let magictype = possible.get_type().clone();
            if i > 0 {
                // trust decays with each further magic candidate
                mag_trust *= 1.0 - self.change_rate;
                mag_neg *= 1.0 + self.change_rate;
            }
            if mag_trust != 1.0 {
                trust1[0] = mag_trust;
                negtrust1[0] = mag_neg;
                match &meta_media_type {
                    Some(meta) if met_trust != 1.0 => {
                        if magictype == *meta {
                            trust1[1] = met_trust;
                            negtrust1[1] = met_neg;
                        } else {
                            trust1[1] = 1.0 - met_trust;
                            negtrust1[1] = 1.0 - met_neg;
                        }
                    }
                    _ => {
                        trust1[1] = 1.0;
                        negtrust1[1] = 1.0;
                    }
                }
                match &extension_media_type {
                    Some(ext) if ext_trust != 1.0 => {
                        if magictype == *ext {
                            trust1[2] = ext_trust;
                            negtrust1[2] = ext_neg;
                        } else {
                            trust1[2] = 1.0 - ext_trust;
                            negtrust1[2] = 1.0 - ext_neg;
                        }
                    }
                    _ => {
                        trust1[2] = 1.0;
                        negtrust1[2] = 1.0;
                    }
                }
            } else {
                results[0] = 0.1;
            }

            let mut trust2 = [0f32; 3];
            let mut negtrust2 = [0f32; 3];
            if metadata_mime_type.is_some() && met_trust != 1.0 {
                let meta = meta_media_type.as_ref().expect("a meta type");
                trust2[1] = met_trust;
                negtrust2[1] = met_neg;
                if mag_trust != 1.0 {
                    if *meta == magictype {
                        trust2[0] = mag_trust;
                        negtrust2[0] = mag_neg;
                    } else {
                        trust2[0] = 1.0 - mag_trust;
                        negtrust2[0] = 1.0 - mag_neg;
                    }
                } else {
                    trust2[0] = 1.0;
                    negtrust2[0] = 1.0;
                }
                match &extension_media_type {
                    Some(ext) if ext_trust != 1.0 => {
                        if meta == ext {
                            trust2[2] = ext_trust;
                            negtrust2[2] = ext_neg;
                        } else {
                            trust2[2] = 1.0 - ext_trust;
                            negtrust2[2] = 1.0 - ext_neg;
                        }
                    }
                    _ => {
                        trust2[2] = 1.0;
                        negtrust2[2] = 1.0;
                    }
                }
            } else {
                results[1] = 0.1;
            }

            let mut trust3 = [0f32; 3];
            let mut negtrust3 = [0f32; 3];
            match &extension_media_type {
                Some(ext) if ext_trust != 1.0 => {
                    trust3[2] = ext_trust;
                    negtrust3[2] = ext_neg;
                    if mag_trust != 1.0 {
                        if magictype == *ext {
                            trust3[0] = mag_trust;
                            negtrust3[0] = mag_neg;
                        } else {
                            trust3[0] = 1.0 - mag_trust;
                            negtrust3[0] = 1.0 - mag_neg;
                        }
                    } else {
                        trust3[0] = 1.0;
                        negtrust3[0] = 1.0;
                    }
                    match &meta_media_type {
                        Some(meta) if met_trust != 1.0 => {
                            if meta == ext {
                                trust3[1] = met_trust;
                                negtrust3[1] = met_neg;
                            } else {
                                trust3[1] = 1.0 - met_trust;
                                negtrust3[1] = 1.0 - met_neg;
                            }
                        }
                        _ => {
                            trust3[1] = 1.0;
                            negtrust3[1] = 1.0;
                        }
                    }
                }
                _ => results[2] = 0.1,
            }

            // the posterior probability of each method's type
            let posterior = |prior: f32, trust: &[f32; 3], negtrust: &[f32; 3]| {
                let mut p_prime = prior;
                let mut deno = 1.0 - prior;
                for j in 0..3 {
                    p_prime *= trust[j];
                    if trust[j] != 1.0 {
                        deno *= negtrust[j];
                    }
                }
                p_prime / (p_prime + deno)
            };
            if results[0] == 0.0 {
                results[0] = posterior(self.prior_magic_file_type, &trust1, &negtrust1);
            }
            if max_prob < results[0] {
                max_prob = results[0];
                best_estimate = Some(magictype.clone());
            }
            if results[1] == 0.0 {
                results[1] = posterior(self.prior_meta_file_type, &trust2, &negtrust2);
            }
            if max_prob < results[1] {
                max_prob = results[1];
                best_estimate = meta_media_type.clone();
            }
            if results[2] == 0.0 {
                results[2] = posterior(self.prior_extension_file_type, &trust3, &negtrust3);
            }
            if max_prob < results[2] {
                max_prob = results[2];
                best_estimate = extension_media_type.clone();
            }
        }
        if max_prob < self.threshold {
            Some(root.clone())
        } else {
            best_estimate
        }
    }
}

impl Detector for ProbabilisticMimeDetectionSelector {
    /// Magic on the first `getMinLength()` bytes, the resource name's last
    /// path segment and the `Content-Type` header, weighed together. A
    /// `null` best estimate in Java (see [`Builder::threshold`]) is
    /// `application/octet-stream`.
    fn detect(
        &self,
        tis: Option<&mut TikaInputStream>,
        metadata: &mut Metadata,
        _context: &ParseContext,
    ) -> io::Result<MediaType> {
        let types = &*self.mime_types;
        let mut possible_types = Vec::new();
        if let Some(tis) = tis {
            tis.mark(types.get_min_length());
            let prefix = read_magic_header(tis, types.get_min_length());
            // Java: finally { tis.reset(); } -- a failing reset wins
            tis.reset()?;
            possible_types = types.get_mime_types_for_bytes(&prefix?);
        }

        let mut ext_hint = None;
        if let Some(resource_name) = metadata.get(&*tika_core_properties::RESOURCE_NAME_KEY) {
            // a URI's last path segment, or the whole name if it is not one
            if let (Some(name), _) = MimeTypes::resource_name_hint(resource_name) {
                ext_hint = Some(types.get_mime_type(&name));
            }
        }

        // a malformed type name is ignored
        let meta_hint = metadata
            .get(&*http_headers::CONTENT_TYPE)
            .and_then(|name| types.for_name(name).ok());

        Ok(self
            .apply_probabilities(possible_types, ext_hint, meta_hint)
            .unwrap_or_else(|| OCTET_STREAM.clone()))
    }

    fn class_name(&self) -> &'static str {
        "org.apache.tika.mime.ProbabilisticMimeDetectionSelector"
    }
}

/// `ProbabilisticMimeDetectionSelector.Builder`: a 0 (the default) keeps
/// the selector's default for that parameter.
#[derive(Debug, Clone, Copy, Default)]
pub struct Builder {
    prior_magic_file_type: f32,
    prior_extension_file_type: f32,
    prior_meta_file_type: f32,
    magic_trust: f32,
    extension_trust: f32,
    meta_trust: f32,
    magic_neg: f32,
    extension_neg: f32,
    meta_neg: f32,
    threshold: f32,
}

impl Builder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn prior_magic_file_type(mut self, prior: f32) -> Self {
        self.prior_magic_file_type = prior;
        self
    }

    pub fn prior_extension_file_type(mut self, prior: f32) -> Self {
        self.prior_extension_file_type = prior;
        self
    }

    pub fn prior_meta_file_type(mut self, prior: f32) -> Self {
        self.prior_meta_file_type = prior;
        self
    }

    /// `magic_trust(trust)`: only whether it is set counts; the selector
    /// then takes [`extension_neg`](Self::extension_neg)'s value (a Java
    /// bug, kept).
    pub fn magic_trust(mut self, trust: f32) -> Self {
        self.magic_trust = trust;
        self
    }

    pub fn extension_trust(mut self, trust: f32) -> Self {
        self.extension_trust = trust;
        self
    }

    pub fn meta_trust(mut self, trust: f32) -> Self {
        self.meta_trust = trust;
        self
    }

    pub fn magic_neg(mut self, trust: f32) -> Self {
        self.magic_neg = trust;
        self
    }

    pub fn extension_neg(mut self, trust: f32) -> Self {
        self.extension_neg = trust;
        self
    }

    pub fn meta_neg(mut self, trust: f32) -> Self {
        self.meta_neg = trust;
        self
    }

    /// `threshold(threshold)`: at 0.1 or less, Java can return `null`;
    /// see [`ProbabilisticMimeDetectionSelector`]'s `detect`.
    pub fn threshold(mut self, threshold: f32) -> Self {
        self.threshold = threshold;
        self
    }

    /// `build2()`: a selector over the default types.
    pub fn build2(&self) -> ProbabilisticMimeDetectionSelector {
        ProbabilisticMimeDetectionSelector::with_builder(self)
    }
}
