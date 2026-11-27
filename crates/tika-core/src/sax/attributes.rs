// SPDX-License-Identifier: Apache-2.0

//! `org.xml.sax.Attributes` as its standard implementation,
//! `org.xml.sax.helpers.AttributesImpl`.

/// One attribute: namespace URI, local name, qualified name, type
/// (`"CDATA"` for most) and value.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Attribute {
    uri: String,
    local_name: String,
    q_name: String,
    type_: String,
    value: String,
}

/// An element's attributes, in order (`AttributesImpl`). Getters by index
/// return `None` where Java returns `null`; lookups return `None` where
/// Java returns `-1`/`null`. Setters given a bad index panic with Java's
/// `ArrayIndexOutOfBoundsException` message.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Attributes {
    list: Vec<Attribute>,
}

fn bad_index(index: usize) -> ! {
    panic!("Attempt to modify attribute at illegal index: {index}")
}

impl Attributes {
    /// `new AttributesImpl()`.
    pub fn new() -> Self {
        Attributes::default()
    }

    /// `getLength()`.
    pub fn get_length(&self) -> usize {
        self.list.len()
    }

    pub fn get_uri(&self, index: usize) -> Option<&str> {
        self.list.get(index).map(|a| a.uri.as_str())
    }

    pub fn get_local_name(&self, index: usize) -> Option<&str> {
        self.list.get(index).map(|a| a.local_name.as_str())
    }

    pub fn get_q_name(&self, index: usize) -> Option<&str> {
        self.list.get(index).map(|a| a.q_name.as_str())
    }

    pub fn get_type(&self, index: usize) -> Option<&str> {
        self.list.get(index).map(|a| a.type_.as_str())
    }

    pub fn get_value(&self, index: usize) -> Option<&str> {
        self.list.get(index).map(|a| a.value.as_str())
    }

    /// `getIndex(uri, localName)`.
    pub fn get_index_ns(&self, uri: &str, local_name: &str) -> Option<usize> {
        self.list
            .iter()
            .position(|a| a.uri == uri && a.local_name == local_name)
    }

    /// `getIndex(qName)`.
    pub fn get_index(&self, q_name: &str) -> Option<usize> {
        self.list.iter().position(|a| a.q_name == q_name)
    }

    /// `getType(uri, localName)`.
    pub fn get_type_ns(&self, uri: &str, local_name: &str) -> Option<&str> {
        self.get_index_ns(uri, local_name)
            .and_then(|i| self.get_type(i))
    }

    /// `getType(qName)`.
    pub fn get_type_by_q_name(&self, q_name: &str) -> Option<&str> {
        self.get_index(q_name).and_then(|i| self.get_type(i))
    }

    /// `getValue(uri, localName)`.
    pub fn get_value_ns(&self, uri: &str, local_name: &str) -> Option<&str> {
        self.get_index_ns(uri, local_name)
            .and_then(|i| self.get_value(i))
    }

    /// `getValue(qName)`.
    pub fn get_value_by_q_name(&self, q_name: &str) -> Option<&str> {
        self.get_index(q_name).and_then(|i| self.get_value(i))
    }

    /// `clear()`.
    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// `setAttributes(atts)`: a copy of `atts`.
    pub fn set_attributes(&mut self, atts: &Attributes) {
        self.list.clone_from(&atts.list);
    }

    /// `addAttribute(uri, localName, qName, type, value)`.
    pub fn add_attribute(
        &mut self,
        uri: &str,
        local_name: &str,
        q_name: &str,
        type_: &str,
        value: &str,
    ) {
        self.list.push(Attribute {
            uri: uri.to_string(),
            local_name: local_name.to_string(),
            q_name: q_name.to_string(),
            type_: type_.to_string(),
            value: value.to_string(),
        });
    }

    /// `setAttribute(index, uri, localName, qName, type, value)`.
    pub fn set_attribute(
        &mut self,
        index: usize,
        uri: &str,
        local_name: &str,
        q_name: &str,
        type_: &str,
        value: &str,
    ) {
        let a = self.list.get_mut(index).unwrap_or_else(|| bad_index(index));
        *a = Attribute {
            uri: uri.to_string(),
            local_name: local_name.to_string(),
            q_name: q_name.to_string(),
            type_: type_.to_string(),
            value: value.to_string(),
        };
    }

    /// `removeAttribute(index)`.
    pub fn remove_attribute(&mut self, index: usize) {
        if index >= self.list.len() {
            bad_index(index);
        }
        self.list.remove(index);
    }

    fn at(&mut self, index: usize) -> &mut Attribute {
        self.list.get_mut(index).unwrap_or_else(|| bad_index(index))
    }

    pub fn set_uri(&mut self, index: usize, uri: &str) {
        self.at(index).uri = uri.to_string();
    }

    pub fn set_local_name(&mut self, index: usize, local_name: &str) {
        self.at(index).local_name = local_name.to_string();
    }

    pub fn set_q_name(&mut self, index: usize, q_name: &str) {
        self.at(index).q_name = q_name.to_string();
    }

    pub fn set_type(&mut self, index: usize, type_: &str) {
        self.at(index).type_ = type_.to_string();
    }

    pub fn set_value(&mut self, index: usize, value: &str) {
        self.at(index).value = value.to_string();
    }
}
