// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.XMPMM`.

use super::Property;

pub const NAMESPACE_URI: &str = "http://ns.adobe.com/xap/1.0/mm/";
pub const PREFIX: &str = "xmpMM";
/// The xmpMM prefix followed by the colon delimiter
pub const PREFIX_: &str = "xmpMM:";

properties! {
    /// The common identifier for all versions and renditions of a resource.
    DOCUMENTID = Property::external_text("xmpMM:DocumentID");
    /// An identifier for a specific incarnation of a resource, updated each
    /// time a file is saved.
    INSTANCEID = Property::external_text("xmpMM:InstanceID");
    /// The common identifier for the original resource from which the current
    /// resource is derived. For example, if you save a resource to a different
    /// format, then save that one to another format, each save operation
    /// should generate a new xmpMM:DocumentID that uniquely identifies the
    /// resource in that format, but should retain the ID of the source file
    /// here.
    ORIGINAL_DOCUMENTID = Property::external_text("xmpMM:OriginalDocumentID");
    /// The rendition class name for this resource. This property should be
    /// absent or set to default for a resource that is not a derived rendition
    RENDITION_CLASS = Property::external_open_choice("xmpMM:RenditionClass", &["default", "draft", "low-res", "proof", "screen", "thumbnail"]);
    /// Can be used to provide additional rendition parameters that are too
    /// complex or verbose to encode in xmpMM:RenditionClass
    RENDITION_PARAMS = Property::external_text("xmpMM:RenditionParams");
    /// Instance id in the XMPMM's history section
    HISTORY_EVENT_INSTANCEID = Property::external_text_bag("xmpMM:History:InstanceID");
    /// Action in the XMPMM's history section
    HISTORY_ACTION = Property::external_text_bag("xmpMM:History:Action");
    /// When the action occurred in the XMPMM's history section
    HISTORY_WHEN = Property::external_text_bag("xmpMM:History:When");
    /// Software agent that created the action in the XMPMM's history section
    HISTORY_SOFTWARE_AGENT = Property::external_text_bag("xmpMM:History:SoftwareAgent");
    /// Part of the resource changed by the action (XMPMM history section).
    HISTORY_CHANGED = Property::external_text_bag("xmpMM:History:Changed");
    /// Additional parameters describing the action (XMPMM history section).
    HISTORY_PARAMETERS = Property::external_text_bag("xmpMM:History:Parameters");
    /// Document id for the document that this document was derived from
    DERIVED_FROM_DOCUMENTID = Property::external_text("xmpMM:DerivedFrom:DocumentID");
    /// Instance id for the document instance that this document was derived
    /// from
    DERIVED_FROM_INSTANCEID = Property::external_text("xmpMM:DerivedFrom:InstanceID");
    /// Original document id of the source this document was derived from.
    DERIVED_FROM_ORIGINAL_DOCUMENTID = Property::external_text("xmpMM:DerivedFrom:OriginalDocumentID");
    /// Rendition class of the source this document was derived from.
    DERIVED_FROM_RENDITION_CLASS = Property::external_text("xmpMM:DerivedFrom:RenditionClass");
}
