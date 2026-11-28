// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.ElementMappingContentHandler`.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::detect::QName;
use crate::sax::{Attributes, ContentHandler, SaxResult};

/// `getQNameAsString(qname)`: the local part (the port's `QName` has no
/// prefix; no Tika mapping sets one).
fn q_name_as_string(q: &QName) -> &str {
    &q.local_part
}

/// `ElementMappingContentHandler.TargetElement`: the element a source
/// element becomes, and the attributes it keeps, renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetElement {
    mapped_tag_name: QName,
    attributes_mapping: HashMap<QName, QName>,
}

impl TargetElement {
    /// `new TargetElement(mappedTagName, attributesMapping)`.
    pub fn with_attributes(
        mapped_tag_name: QName,
        attributes_mapping: HashMap<QName, QName>,
    ) -> Self {
        TargetElement {
            mapped_tag_name,
            attributes_mapping,
        }
    }

    /// `new TargetElement(mappedTagURI, mappedTagLocalName)`: no attributes
    /// kept.
    pub fn new(mapped_tag_uri: &str, mapped_tag_local_name: &str) -> Self {
        Self::with_attributes(
            QName::new(mapped_tag_uri, mapped_tag_local_name),
            HashMap::new(),
        )
    }

    pub fn get_mapped_tag_name(&self) -> &QName {
        &self.mapped_tag_name
    }

    pub fn get_attributes_mapping(&self) -> &HashMap<QName, QName> {
        &self.attributes_mapping
    }

    /// `mapAttributes(atts)`: the mapped attributes, renamed, in their
    /// order; the others are dropped.
    pub fn map_attributes(&self, atts: &Attributes) -> Attributes {
        let mut natts = Attributes::new();
        for i in 0..atts.get_length() {
            let key = QName::new(
                atts.get_uri(i).unwrap_or_default(),
                atts.get_local_name(i).unwrap_or_default(),
            );
            if let Some(name) = self.attributes_mapping.get(&key) {
                natts.add_attribute(
                    &name.namespace_uri,
                    &name.local_part,
                    q_name_as_string(name),
                    atts.get_type(i).unwrap_or_default(),
                    atts.get_value(i).unwrap_or_default(),
                );
            }
        }
        natts
    }
}

/// Passes on only the mapped elements, renamed (with their mapped
/// attributes); other elements' start and end are dropped, every other
/// event passes through.
pub struct ElementMappingContentHandler<'a> {
    handler: Box<dyn ContentHandler + 'a>,
    /// shared: Tika's parsers keep one static map
    mappings: Arc<HashMap<QName, TargetElement>>,
}

impl fmt::Debug for ElementMappingContentHandler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ElementMappingContentHandler")
            .field("mappings", &self.mappings)
            .finish_non_exhaustive()
    }
}

impl<'a> ElementMappingContentHandler<'a> {
    pub fn new(
        handler: impl ContentHandler + 'a,
        mappings: Arc<HashMap<QName, TargetElement>>,
    ) -> Self {
        ElementMappingContentHandler {
            handler: Box::new(handler),
            mappings,
        }
    }
}

impl ContentHandler for ElementMappingContentHandler<'_> {
    fn delegate(&mut self) -> Option<&mut dyn ContentHandler> {
        Some(&mut *self.handler)
    }

    fn delegate_ref(&self) -> Option<&dyn ContentHandler> {
        Some(&*self.handler)
    }

    fn start_element(
        &mut self,
        uri: &str,
        local_name: &str,
        _q_name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        let Some(mapping) = self.mappings.get(&QName::new(uri, local_name)) else {
            return Ok(());
        };
        let tag = &mapping.mapped_tag_name;
        let mapped = mapping.map_attributes(atts);
        match self.handler.start_element(
            &tag.namespace_uri,
            &tag.local_part,
            q_name_as_string(tag),
            &mapped,
        ) {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }

    fn end_element(&mut self, uri: &str, local_name: &str, _q_name: &str) -> SaxResult {
        let Some(mapping) = self.mappings.get(&QName::new(uri, local_name)) else {
            return Ok(());
        };
        let tag = &mapping.mapped_tag_name;
        match self
            .handler
            .end_element(&tag.namespace_uri, &tag.local_part, q_name_as_string(tag))
        {
            Ok(()) => Ok(()),
            Err(e) => self.handle_exception(e),
        }
    }
}
