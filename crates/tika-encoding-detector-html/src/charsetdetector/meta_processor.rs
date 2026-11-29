// SPDX-License-Identifier: Apache-2.0

//! Port of `charsetdetector.MetaProcessor`: the attributes of one `<meta>`
//! tag, per the WHATWG prescan.

use std::collections::HashSet;

use super::charset_detection_result::CharsetDetectionResult;
use super::pre_scanner::get_encoding_from_meta;

#[derive(Debug, Default)]
pub(crate) struct MetaProcessor {
    attribute_names: HashSet<String>,
    got_pragma: bool,
    /// unset, true or false
    need_pragma: Option<bool>,
    detection_result: CharsetDetectionResult,
}

impl MetaProcessor {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Hands the tag's charset on unless it came from a `content`
    /// attribute without `http-equiv="content-type"`.
    pub(crate) fn update_detected_charset(&self, current: &mut CharsetDetectionResult) {
        if self.detection_result.is_found()
            && self
                .need_pragma
                .is_some_and(|need| !(need && !self.got_pragma))
        {
            current.set_charset(self.detection_result.get_charset());
        }
    }

    pub(crate) fn process_attribute(&mut self, name: &str, value: &str) {
        // duplicate attributes are ignored
        if !self.attribute_names.insert(name.to_string()) {
            return;
        }
        match name {
            "http-equiv" => {
                if value == "content-type" {
                    self.got_pragma = true;
                }
            }
            "content" => {
                let charset_name = get_encoding_from_meta(value);
                if !self.detection_result.is_found()
                    && let Some(charset_name) = charset_name
                {
                    self.detection_result.find(charset_name);
                    self.need_pragma = Some(true);
                }
            }
            "charset" => {
                self.detection_result.find(value);
                self.need_pragma = Some(false);
            }
            _ => {}
        }
    }
}
