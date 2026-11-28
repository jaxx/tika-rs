// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.XMPIdq`.

use super::Property;

pub const NAMESPACE_URI: &str = "http://ns.adobe.com/xmp/identifier/qual/1.0/";
pub const PREFIX: &str = "xmpidq";
/// The xmpidq prefix followed by the colon delimiter
pub const PREFIX_: &str = "xmpidq:";

properties! {
    /// A qualifier providing the name of the formal identification scheme used
    /// for an item in the xmp:Identifier array.
    SCHEME = Property::external_text("xmpidq:Scheme");
}
