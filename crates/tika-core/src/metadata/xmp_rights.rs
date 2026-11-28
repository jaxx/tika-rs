// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.XMPRights`.
//!
//! XMP Rights management schema.
//!
//! A collection of property constants for the rights management properties
//! defined in the XMP standard.

use super::Property;

pub const NAMESPACE_URI_XMP_RIGHTS: &str = "http://ns.adobe.com/xap/1.0/rights/";
pub const PREFIX_XMP_RIGHTS: &str = "xmpRights";
/// The xmpRights prefix followed by the colon delimiter
pub const PREFIX_: &str = "xmpRights:";

properties! {
    /// A Web URL for a rights management certificate.
    CERTIFICATE = Property::internal_text("xmpRights:Certificate");
    /// When true, indicates that this is a rights-managed resource. When
    /// false, indicates that this is a public-domain resource. Omit if the
    /// state is unknown.
    MARKED = Property::internal_boolean("xmpRights:Marked");
    /// A list of legal owners of the resource.
    OWNER = Property::internal_text_bag("xmpRights:Owner");
    /// A word or short phrase that identifies a resource as a member of a
    /// userdefined collection. TODO This is actually a language alternative
    /// property
    USAGE_TERMS = Property::internal_text("xmpRights:UsageTerms");
    /// A Web URL for a statement of the ownership and usage rights for this
    /// resource.
    WEB_STATEMENT = Property::internal_text("xmpRights:WebStatement");
}
