// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.IPTC`.
//!
//! IPTC photo metadata schema.
//!
//! A collection of property definition constants for the photo metadata
//! properties defined in the IPTC standard.

use std::sync::LazyLock;

use super::{Property, dublin_core};

pub const NAMESPACE_URI_IPTC_CORE: &str = "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/";
pub const NAMESPACE_URI_IPTC_EXT: &str = "http://iptc.org/std/Iptc4xmpExt/2008-02-29/";
pub const NAMESPACE_URI_PLUS: &str = "http://ns.useplus.org/ldf/xmp/1.0/";
pub const PREFIX_IPTC_CORE: &str = "Iptc4xmpCore";
pub const PREFIX_IPTC_EXT: &str = "Iptc4xmpExt";
pub const PREFIX_PLUS: &str = "plus";

pub static PROPERTY_GROUP_IPTC_CORE: LazyLock<Vec<Property>> = LazyLock::new(|| {
    vec![
        CITY.clone(),
        COUNTRY.clone(),
        COUNTRY_CODE.clone(),
        dublin_core::DESCRIPTION.clone(),
        HEADLINE.clone(),
        INTELLECTUAL_GENRE.clone(),
        dublin_core::SUBJECT.clone(),
        PROVINCE_OR_STATE.clone(),
        SCENE_CODE.clone(),
        SUBJECT_CODE.clone(),
        SUBLOCATION.clone(),
        DATE_CREATED.clone(),
        DESCRIPTION_WRITER.clone(),
        INSTRUCTIONS.clone(),
        JOB_ID.clone(),
        dublin_core::TITLE.clone(),
        dublin_core::RIGHTS.clone(),
        dublin_core::CREATOR.clone(),
        CREATORS_JOB_TITLE.clone(),
        CREDIT_LINE.clone(),
        RIGHTS_USAGE_TERMS.clone(),
        SOURCE.clone(),
        CONTACT_INFO_ADDRESS.clone(),
        CONTACT_INFO_CITY.clone(),
        CONTACT_INFO_COUNTRY.clone(),
        CONTACT_INFO_EMAIL.clone(),
        CONTACT_INFO_PHONE.clone(),
        CONTACT_INFO_POSTAL_CODE.clone(),
        CONTACT_INFO_STATE_PROVINCE.clone(),
        CONTACT_INFO_WEB_URL.clone(),
    ]
});

pub static PROPERTY_GROUP_IPTC_EXT: LazyLock<Vec<Property>> = LazyLock::new(|| {
    vec![
        ADDITIONAL_MODEL_INFO.clone(),
        ORGANISATION_CODE.clone(),
        CONTROLLED_VOCABULARY_TERM.clone(),
        MODEL_AGE.clone(),
        ORGANISATION_NAME.clone(),
        PERSON.clone(),
        DIGITAL_IMAGE_GUID.clone(),
        DIGITAL_SOURCE_TYPE.clone(),
        EVENT.clone(),
        IMAGE_SUPPLIER_ID.clone(),
        IMAGE_SUPPLIER_NAME.clone(),
        IMAGE_SUPPLIER_IMAGE_ID.clone(),
        IPTC_LAST_EDITED.clone(),
        MAX_AVAIL_HEIGHT.clone(),
        MAX_AVAIL_WIDTH.clone(),
        PLUS_VERSION.clone(),
        COPYRIGHT_OWNER_ID.clone(),
        COPYRIGHT_OWNER_NAME.clone(),
        IMAGE_CREATOR_ID.clone(),
        IMAGE_CREATOR_NAME.clone(),
        LICENSOR_ID.clone(),
        LICENSOR_NAME.clone(),
        LICENSOR_CITY.clone(),
        LICENSOR_COUNTRY.clone(),
        LICENSOR_EMAIL.clone(),
        LICENSOR_EXTENDED_ADDRESS.clone(),
        LICENSOR_POSTAL_CODE.clone(),
        LICENSOR_REGION.clone(),
        LICENSOR_STREET_ADDRESS.clone(),
        LICENSOR_TELEPHONE_1.clone(),
        LICENSOR_TELEPHONE_2.clone(),
        LICENSOR_URL.clone(),
        MINOR_MODEL_AGE_DISCLOSURE.clone(),
        MODEL_RELEASE_ID.clone(),
        MODEL_RELEASE_STATUS.clone(),
        PROPERTY_RELEASE_ID.clone(),
        PROPERTY_RELEASE_STATUS.clone(),
        ARTWORK_OR_OBJECT_DETAIL_COPYRIGHT_NOTICE.clone(),
        ARTWORK_OR_OBJECT_DETAIL_CREATOR.clone(),
        ARTWORK_OR_OBJECT_DETAIL_DATE_CREATED.clone(),
        ARTWORK_OR_OBJECT_DETAIL_SOURCE.clone(),
        ARTWORK_OR_OBJECT_DETAIL_SOURCE_INVENTORY_NUMBER.clone(),
        ARTWORK_OR_OBJECT_DETAIL_TITLE.clone(),
        LOCATION_SHOWN_CITY.clone(),
        LOCATION_SHOWN_COUNTRY_CODE.clone(),
        LOCATION_SHOWN_COUNTRY_NAME.clone(),
        LOCATION_SHOWN_PROVINCE_OR_STATE.clone(),
        LOCATION_SHOWN_SUBLOCATION.clone(),
        LOCATION_SHOWN_WORLD_REGION.clone(),
        LOCATION_CREATED_CITY.clone(),
        LOCATION_CREATED_COUNTRY_CODE.clone(),
        LOCATION_CREATED_COUNTRY_NAME.clone(),
        LOCATION_CREATED_PROVINCE_OR_STATE.clone(),
        LOCATION_CREATED_SUBLOCATION.clone(),
        LOCATION_CREATED_WORLD_REGION.clone(),
        REGISTRY_ENTRY_CREATED_ITEM_ID.clone(),
        REGISTRY_ENTRY_CREATED_ORGANISATION_ID.clone(),
    ]
});

properties! {
    /// Name of the city the content is focussing on -- either the place shown
    /// in visual media or referenced by text or audio media. This element is
    /// at the third level of a top-down geographical hierarchy.
    ///
    /// This is a detail of a location with blurred semantics as it does not
    /// clearly indicate whether it is the location in the image or the
    /// location the photo was taken - which can be different. Two more concise
    /// properties are available in IPTC Extension with Location Created and
    /// Location Shown in the Image.
    ///
    /// Maps to this IIM property: 2:90 City
    CITY = Property::internal_text("photoshop:City");
    /// Full name of the country the content is focussing on -- either the
    /// country shown in visual media or referenced in text or audio media.
    /// This element is at the top/first level of a top- down geographical
    /// hierarchy. The full name should be expressed as a verbal name and not
    /// as a code, a code should go to the element "CountryCode"
    ///
    /// This is a detail of a location with blurred semantics as it does not
    /// clearly indicate whether it is the location in the image or the
    /// location the photo was taken - which can be different. Two more concise
    /// properties are available in IPTC Extension with Location Created and
    /// Location Shown in the Image.
    ///
    /// Maps to this IIM property: 2:101 Country/Primary Location Name
    COUNTRY = Property::internal_text("photoshop:Country");
    /// Code of the country the content is focussing on -- either the country
    /// shown in visual media or referenced in text or audio media. This
    /// element is at the top/first level of a top-down geographical hierarchy.
    /// The code should be taken from ISO 3166 two or three letter code. The
    /// full name of a country should go to the "Country" element.
    ///
    /// This is a detail of a location with blurred semantics as it does not
    /// clearly indicate whether it is the location in the image or the
    /// location the photo was taken - which can be different. Two more concise
    /// properties are available in IPTC Extension with Location Created and
    /// Location Shown in the Image.
    ///
    /// Maps to this IIM property: 2:100 Country/Primary Location Code
    COUNTRY_CODE = Property::internal_text("Iptc4xmpCore:CountryCode");
    /// A textual description, including captions, of the item's content,
    /// particularly used where the object is not text.
    ///
    /// Note: the XMP property (dc:description) which stores the value of this
    /// IPTC Core property is of type Lang Alt. Hence any software agent
    /// dealing with this property must abide to the processing rules for Lang
    /// Alt value type as specified by the XMP specifications.
    ///
    /// Maps to this IIM property: 2:120 Caption/Abstract
    DESCRIPTION = Property::internal_text_bag("dc:description");
    /// A brief synopsis of the caption. Headline is not the same as Title.
    ///
    /// Maps to this IIM property: 2:105 Headline
    HEADLINE = Property::internal_text("photoshop:Headline");
    /// Describes the nature, intellectual, artistic or journalistic
    /// characteristic of a item, not specifically its content.
    ///
    /// The IPTC recognizes that the corresponding IPTC Genre NewsCodes needs
    /// photo specific extension to be better usable with this field (as of the
    /// release of this standard in the year 2008).
    ///
    /// Maps to this IIM property: 2:04 Object Attribute Reference
    INTELLECTUAL_GENRE = Property::internal_text("Iptc4xmpCore:IntellectualGenre");
    /// Keywords to express the subject of the content. Keywords may be free
    /// text and don't have to be taken from a controlled vocabulary. Codes
    /// from the controlled vocabulary IPTC Subject NewsCodes must go to the
    /// "Subject Code" field.
    ///
    /// Single values of this field should not be restricted to single words
    /// but must allow for phrases as well.
    ///
    /// Maps to this IIM property: 2:25 Keywords
    KEYWORDS = Property::internal_text_bag("dc:subject");
    /// Name of the subregion of a country -- either called province or state
    /// or anything else -- the content is focussing on -- either the subregion
    /// shown in visual media or referenced by text or audio media. This
    /// element is at the second level of a top-down geographical hierarchy.
    ///
    /// This is a detail of a location with blurred semantics as it does not
    /// clearly indicate whether it is the location in the image or the
    /// location the photo was taken - which can be different. Two more concise
    /// properties are available in IPTC Extension with Location Created and
    /// Location Shown in the Image.
    ///
    /// Maps to this IIM property: 2:95 Province/State
    PROVINCE_OR_STATE = Property::internal_text("photoshop:State");
    /// Describes the scene of a news content. Specifies one or more terms from
    /// the IPTC "Scene-NewsCodes". Each Scene is represented as a string of 6
    /// digits in an unordered list.
    ///
    /// Note: Only Scene values from this IPTC taxonomy should be used here.
    /// More about the IPTC Scene-NewsCodes at www.newscodes.org.
    SCENE_CODE = Property::internal_text_bag("Iptc4xmpCore:Scene");
    /// Specifies one or more Subjects from the IPTC Subject-NewsCodes taxonomy
    /// to categorise the content. Each Subject is represented as a string of 8
    /// digits in an unordered list.
    ///
    /// Note: Only Subjects from a controlled vocabulary should be used here,
    /// free text has to be put into the Keyword element. More about IPTC
    /// Subject-NewsCodes at www.newscodes.org.
    SUBJECT_CODE = Property::internal_text_bag("Iptc4xmpCore:SubjectCode");
    /// Name of a sublocation the content is focussing on -- either the
    /// location shown in visual media or referenced by text or audio media.
    /// This location name could either be the name of a sublocation to a city
    /// or the name of a well known location or (natural) monument outside a
    /// city. In the sense of a sublocation to a city this element is at the
    /// fourth level of a top-down geographical hierarchy.
    ///
    /// This is a detail of a location with blurred semantics as it does not
    /// clearly indicate whether it is the location in the image or the
    /// location the photo was taken - which can be different. Two more concise
    /// properties are available in IPTC Extension with Location Created and
    /// Location Shown in the Image.
    ///
    /// Maps to this IIM property: 2:92 Sublocation
    SUBLOCATION = Property::internal_text("Iptc4xmpCore:Location");
    /// Designates the date and optionally the time the intellectual content
    /// was created rather than the date of the creation of the physical
    /// representation.
    ///
    /// If a software system requires explicit time values and no time is given
    /// by the Date Created property the software system should default the
    /// time to 00:00:00. If the software system does not require an explicit
    /// time value the time part should be left empty as it is.
    ///
    /// Note 1: Any content of the IIM dataset 2:60, Time Created, should be
    /// merged to this element. Note 2: Implementers are encouraged to provide
    /// the creation date and time from the EXIF data of a digital camera to
    /// the user for entering this date for the first time.
    ///
    /// Maps to this IIM property: 2:55 Date Created
    DATE_CREATED = Property::internal_date("photoshop:DateCreated");
    /// Identifier or the name of the person involved in writing, editing or
    /// correcting the description of the content.
    ///
    /// Maps to this IIM property: 2:122 Writer/Editor
    DESCRIPTION_WRITER = Property::internal_text("photoshop:CaptionWriter");
    /// Any of a number of instructions from the provider or creator to the
    /// receiver of the item.
    ///
    /// Maps to this IIM property: 2:40 Special Instruction
    INSTRUCTIONS = Property::internal_text("photoshop:Instructions");
    /// Number or identifier for the purpose of improved workflow handling.
    /// This is a user created identifier related to the job for which the item
    /// is supplied.
    ///
    /// Note: As this identifier references a job of the receiver's workflow it
    /// must first be issued by the receiver, then transmitted to the creator
    /// or provider of the news object and finally added by the creator to this
    /// field.
    ///
    /// Maps to this IIM property: 2:103 Original Transmission Reference
    JOB_ID = Property::internal_text("photoshop:TransmissionReference");
    /// A shorthand reference for the item. Title provides a short human
    /// readable name which can be a text and/or numeric reference. It is not
    /// the same as Headline.
    ///
    /// Many use the Title field to store the filename of the image, though the
    /// field may be used in many ways. Formal identifiers are provided by the
    /// Digital Image Id, or the Registry Entry property of the IPTC Extension.
    ///
    /// Note 1: This element aligns with the use of Dublin Core's "Title"
    /// element. Note 2: the XMP property (dc:title) which stores the value of
    /// this IPTC Core property is of type Lang Alt. Hence any software agent
    /// dealing with this property must abide to the processing rules for Lang
    /// Alt value type as specified by the XMP specifications.
    ///
    /// Maps to this IIM property: 2:05 Object Name
    TITLE = Property::internal_text_bag("dc:title");
    /// Contains any necessary copyright notice for claiming the intellectual
    /// property for this item and should identify the current owner of the
    /// copyright for the item. Other entities like the creator of the item may
    /// be added in the corresponding field. Notes on usage rights should be
    /// provided in "Rights usage terms".
    ///
    /// Copyright ownership can be expressed in a more controlled way using the
    /// PLUS fields "Copyright Owner", "Copyright Owner ID", "Copyright Owner
    /// Name" of the IPTC Extension. It is the user's responsibility to keep
    /// the values of the four fields in sync.
    ///
    /// Note: the XMP property (dc:rights) which stores the value of this IPTC
    /// Core property is of type Lang Alt. Hence any software agent dealing
    /// with this property must abide to the processing rules for Lang Alt
    /// value type as specified by the XMP specifications.
    ///
    /// Maps to this IIM property: 2:116 Copyright Notice
    COPYRIGHT_NOTICE = Property::internal_text_bag("dc:rights");
    /// Contains the name of the person who created the content of this item, a
    /// photographer for photos, a graphic artist for graphics, or a writer for
    /// textual news, but in cases where the photographer should not be
    /// identified the name of a company or organisation may be appropriate.
    ///
    /// The creator can be expressed in a more controlled way using the "Image
    /// Creator" of PLUS in the IPTC Extension additionally. It is the user's
    /// responsibility to keep the values of the IPTC Core and the PLUS fields
    /// in sync.
    ///
    /// Maps to this IIM property: 2:80 By-line
    CREATOR = Property::internal_text_bag("dc:creator");
    /// The creator's contact information provides all necessary information to
    /// get in contact with the creator of this item and comprises a set of
    /// sub-properties for proper addressing.
    ///
    /// The IPTC Extension Licensor fields should be used instead of these
    /// Creator's Contact Info fields if you are using IPTC Extension fields.
    /// If the creator is also the licensor his or her contact information
    /// should be provided in the Licensor fields.
    ///
    /// Note 1 to user interface implementers: All sub-properties of "Creator's
    /// contact information" should be shown as group on the form. Note 2: the
    /// CreatorContactInfo sub-properties' naming aligns with the vCard
    /// specification RFC 2426.
    CREATORS_CONTACT_INFO = Property::internal_text("Iptc4xmpCore:CreatorContactInfo");
    /// Contains the job title of the person who created the content of this
    /// item. As this is sort of a qualifier the Creator element has to be
    /// filled in as mandatory prerequisite for using Creator's Jobtitle.
    ///
    /// Maps to this IIM property: 2:85 By-line Title
    CREATORS_JOB_TITLE = Property::internal_text("photoshop:AuthorsPosition");
    /// The credit to person(s) and/or organisation(s) required by the supplier
    /// of the item to be used when published. This is a free-text field.
    ///
    /// Note 1: For more formal identifications of the creator or the owner of
    /// the copyrights of this image other rights properties may be used. Note
    /// 2: This property was named "Credit" by the IIM metadata, then it was
    /// renamed to "Provider" in IPTC Core 1.0. In IPTC Core 1.1. it has been
    /// renamed to "Credit Line" as the field is used for this purpose by many
    /// users.
    ///
    /// Maps to this IIM property: 2:110 Credit
    CREDIT_LINE = Property::internal_text("photoshop:Credit");
    /// The licensing parameters of the item expressed in free-text.
    ///
    /// The PLUS fields of the IPTC Extension can be used in parallel to
    /// express the licensed usage in more controlled terms.
    RIGHTS_USAGE_TERMS = Property::internal_text("xmpRights:UsageTerms");
    /// Identifies the original owner of the copyright for the intellectual
    /// content of the item. This could be an agency, a member of an agency or
    /// an individual. Source could be different from Creator and from the
    /// entities in the CopyrightNotice.
    ///
    /// The original owner can never change. For that reason the content of
    /// this property should never be changed or deleted after the information
    /// is entered following the news object's initial creation.
    ///
    /// Maps to this IIM property: 2:115 Source
    SOURCE = Property::internal_text("photoshop:Source");
    /// The contact information address part. Comprises an optional company
    /// name and all required information to locate the building or postbox to
    /// which mail should be sent. To that end, the address is a multiline
    /// field.
    ///
    /// Note 1: to user interface implementers: This field should be part of a
    /// "Contact information" group on the form. Note 2: the ContactInfo naming
    /// aligns with the vCard specification RFC 2426.
    CONTACT_INFO_ADDRESS = Property::internal_text_bag("Iptc4xmpCore:CiAdrExtadr");
    /// The contact information city part.
    ///
    /// Note 1: to user interface implementers: This field should be part of a
    /// "Contact information" group on the form. Note 2: the ContactInfo naming
    /// aligns with the vCard specification RFC 2426.
    CONTACT_INFO_CITY = Property::internal_text("Iptc4xmpCore:CiAdrCity");
    /// The contact information country part.
    ///
    /// Note 1: to user interface implementers: This field should be part of a
    /// "Contact information" group on the form. Note 2: the ContactInfo naming
    /// aligns with the vCard specification RFC 2426.
    CONTACT_INFO_COUNTRY = Property::internal_text("Iptc4xmpCore:CiAdrCtry");
    /// The contact information email address part.
    ///
    /// Multiple email addresses can be given. May have to be separated by a
    /// comma in the user interface.
    ///
    /// Note 1: to user interface implementers: This field should be part of a
    /// "Contact information" group on the form. Note 2 to user interface
    /// implementers: provide sufficient space to fill in multiple e-mail
    /// addresses. Note 3: the ContactInfo naming aligns with the vCard
    /// specification RFC 2426.
    CONTACT_INFO_EMAIL = Property::internal_text_bag("Iptc4xmpCore:CiEmailWork");
    /// The contact information phone number part.
    ///
    /// Multiple numbers can be given. May have to be separated by a comma in
    /// the user interface.
    ///
    /// Note 1: to user interface implementers: This field should be part of a
    /// "Contact information" group on the form. Note 2 to user interface
    /// implementers: provide sufficient space to fill in multiple
    /// international numbers. Note 3: the ContactInfo naming aligns with the
    /// vCard specification RFC 2426.
    CONTACT_INFO_PHONE = Property::internal_text_bag("Iptc4xmpCore:CiTelWork");
    /// The contact information part denoting the local postal code.
    ///
    /// Note 1: to user interface implementers: This field should be part of a
    /// "Contact information" group on the form. Note 2: the ContactInfo naming
    /// aligns with the vCard specification RFC 2426.
    CONTACT_INFO_POSTAL_CODE = Property::internal_text("Iptc4xmpCore:CiAdrPcode");
    /// The contact information part denoting regional information such as
    /// state or province.
    ///
    /// Note 1: to user interface implementers: This field should be part of a
    /// "Contact information" group on the form. Note 2: the ContactInfo naming
    /// aligns with the vCard specification RFC 2426.
    CONTACT_INFO_STATE_PROVINCE = Property::internal_text("Iptc4xmpCore:CiAdrRegion");
    /// The contact information web address part. Multiple addresses can be
    /// given, separated by a comma.
    ///
    /// Note 1: to user interface implementers: This field should be part of a
    /// "Contact information" group on the form. Note 2 to user interface
    /// implementers: provide sufficient space to fill in multiple URLs. Note
    /// 3: the ContactInfo naming aligns with the vCard specification RFC 2426.
    CONTACT_INFO_WEB_URL = Property::internal_text_bag("Iptc4xmpCore:CiUrlWork");
    /// Information about the ethnicity and other facets of the model(s) in a
    /// model-released image.
    ///
    /// Use the Model Age field for the age of model(s).
    ADDITIONAL_MODEL_INFO = Property::internal_text("Iptc4xmpExt:AddlModelInfo");
    /// A set of metadata about artwork or an object in the item
    ARTWORK_OR_OBJECT = Property::internal_text_bag("Iptc4xmpExt:ArtworkOrObject");
    /// A set of metadata about artwork or an object in the item
    ORGANISATION_CODE = Property::internal_text_bag("Iptc4xmpExt:OrganisationInImageCode");
    /// A term to describe the content of the image by a value from a
    /// Controlled Vocabulary.
    ///
    /// This property is part of the Photo Metadata 2008 specifications, but
    /// should not released to the public on the standard Adobe Custom Panels
    /// for IPTC metadata or other user interfaces unless agreed by the IPTC.
    CONTROLLED_VOCABULARY_TERM = Property::internal_text_bag("Iptc4xmpExt:CVterm");
    /// A location the content of the item is about. For photos that is a
    /// location shown in the image.
    ///
    /// If the location the image was taken in is different from this location
    /// the property Location Created should be used too.
    LOCATION_SHOWN = Property::internal_text_bag("Iptc4xmpExt:LocationShown");
    /// Age of the human model(s) at the time this image was taken in a model
    /// released image.
    ///
    /// The user should be aware of any legal implications of providing ages
    /// for young models. Ages below 18 years should not be included.
    MODEL_AGE = Property::internal_text_bag("Iptc4xmpExt:ModelAge");
    /// Name of the organisation or company which is featured in the content.
    ///
    /// May be supplemented by values from a controlled vocabulary in the
    /// Organisation Code field.
    ORGANISATION_NAME = Property::internal_text_bag("Iptc4xmpExt:OrganisationInImageName");
    /// Name of a person the content of the item is about. For photos that is a
    /// person shown in the image.
    PERSON = Property::internal_text_bag("Iptc4xmpExt:PersonInImage");
    /// Globally unique identifier for the item. It is created and applied by
    /// the creator of the item at the time of its creation . This value shall
    /// not be changed after that time.
    ///
    /// The identifier will probably be generated by the technical means of an
    /// imaging device or software and should be applied to the digital image
    /// file as early as possible in its life cycle. This identifier does not
    /// identify any pictured content, particularly in case of a scan of non-
    /// digital images, only this digital representation.
    ///
    /// Any algorithm to create this identifier has to comply with the
    /// technical requirements to create a globally unique id. Any device
    /// creating digital images - e.g. still image cameras, video cameras,
    /// scanners - should create such an identifier right at the time of the
    /// creation of the digital data and add the id to the set of metadata
    /// without compromising performance. It is recommended that this image
    /// identifier allows identifying the device by which the image data and
    /// the GUID were created. IPTC's basic requirements for unique ids are: -
    /// It must be globally unique. Algorithms for this purpose exist. - It
    /// should identify the camera body. - It should identify each individual
    /// photo from this camera body. - It should identify the date and time of
    /// the creation of the picture. - It should be secured against tampering.
    /// This field should be implemented in a way to prove it has not been
    /// changed since its value has been applied. If the identifier has been
    /// created by the imaging device its type and brand can be found in the
    /// Exif/technical metadata.
    DIGITAL_IMAGE_GUID = Property::internal_text("Iptc4xmpExt:DigImageGUID");
    /// The type of the source of this digital image
    DIGITAL_SOURCE_TYPE = Property::internal_text("Iptc4xmpExt:DigitalSourceType");
    /// Names or describes the specific event the content relates to.
    ///
    /// Examples are: a press conference, dedication ceremony, etc. If this is
    /// a sub-event of a larger event both can be provided by the field: e.g.
    /// XXXIX Olympic Summer Games (Beijing): opening ceremony. Unplanned
    /// events could be named by this property too.
    EVENT = Property::internal_text("Iptc4xmpExt:Event");
    /// Both a Registry Item Id and a Registry Organisation Id to record any
    /// registration of this item with a registry.
    ///
    /// Typically an id from a registry is negotiated and applied after the
    /// creation of the digital image.
    ///
    /// Any user interface implementation must show both sub-properties - Item
    /// Id and Organisation Id - as corresponding values. Further an input to
    /// both fields should be made mandatory.
    IMAGE_REGISTRY_ENTRY = Property::internal_text_bag("Iptc4xmpExt:RegistryId");
    /// Identifies the most recent supplier of the item, who is not necessarily
    /// its owner or creator.
    ///
    /// For identifying the supplier either a well known and/or registered
    /// company name or a URL of the company's web site may be used. This
    /// property succeeds the Provider property of IPTC Core 1.0 by its
    /// semantics as that Provider was renamed to Credit Line.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    IMAGE_SUPPLIER = Property::internal_text("plus:ImageSupplier");
    /// Identifies the most recent supplier of the item, who is not necessarily
    /// its owner or creator.
    ///
    /// For identifying the supplier either a well known and/or registered
    /// company name or a URL of the company's web site may be used. This
    /// property succeeds the Provider property of IPTC Core 1.0 by its
    /// semantics as that Provider was renamed to Credit Line.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    IMAGE_SUPPLIER_ID = Property::internal_text("plus:ImageSupplierID");
    /// Identifies the most recent supplier of the item, who is not necessarily
    /// its owner or creator.
    ///
    /// For identifying the supplier either a well known and/or registered
    /// company name or a URL of the company's web site may be used. This
    /// property succeeds the Provider property of IPTC Core 1.0 by its
    /// semantics as that Provider was renamed to Credit Line.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    IMAGE_SUPPLIER_NAME = Property::internal_text("plus:ImageSupplierName");
    /// Optional identifier assigned by the Image Supplier to the image.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    IMAGE_SUPPLIER_IMAGE_ID = Property::internal_text("plus:ImageSupplierImageID");
    /// The date and optionally time when any of the IPTC photo metadata fields
    /// has been last edited
    ///
    /// The public use of this property is deprecated by IPTC Extension version
    /// 1.1. It may only still be used by a private user interface for a use
    /// scoped to a company. If used this field should be a timestamp of the
    /// latest change applied to any of the fields.
    ///
    /// The value of this property should never be set by software. XMP-aware
    /// software should reflect any changes to metadata by the xmp:MetadataDate
    /// property of the XMP Basic scheme.
    IPTC_LAST_EDITED = Property::internal_date("Iptc4xmpExt:IptcLastEdited");
    /// The location the content of the item was created.
    ///
    /// If the location in the image is different from the location the photo
    /// was taken the IPTC Extension property Location Shown in the Image
    /// should be used.
    LOCATION_CREATED = Property::internal_text_bag("Iptc4xmpExt:LocationCreated");
    /// The maximum available height in pixels of the original photo from which
    /// this photo has been derived by downsizing.
    MAX_AVAIL_HEIGHT = Property::internal_integer("Iptc4xmpExt:MaxAvailHeight");
    /// The maximum available width in pixels of the original photo from which
    /// this photo has been derived by downsizing.
    MAX_AVAIL_WIDTH = Property::internal_integer("Iptc4xmpExt:MaxAvailWidth");
    /// The version number of the PLUS standards in place at the time of the
    /// transaction.
    ///
    /// This property was included into the IPTC Extension schema from PLUS
    /// version 1.2 as all other PLUS properties. To reflect this the value of
    /// "PLUS Version" should be set to the string "1.2.0"
    PLUS_VERSION = Property::internal_text("plus:Version");
    /// Owner or owners of the copyright in the licensed image.
    ///
    /// Serves to identify the rights holder/s for the image. The Copyright
    /// Owner, Image Creator and Licensor may be the same or different
    /// entities.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    COPYRIGHT_OWNER = Property::internal_text_bag("plus:CopyrightOwner");
    /// The ID of the owner or owners of the copyright in the licensed image.
    ///
    /// Serves to identify the rights holder/s for the image. The Copyright
    /// Owner, Image Creator and Licensor may be the same or different
    /// entities.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    COPYRIGHT_OWNER_ID = Property::internal_text_bag("plus:CopyrightOwnerID");
    /// The name of the owner or owners of the copyright in the licensed image.
    ///
    /// Serves to identify the rights holder/s for the image. The Copyright
    /// Owner, Image Creator and Licensor may be the same or different
    /// entities.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    COPYRIGHT_OWNER_NAME = Property::internal_text_bag("plus:CopyrightOwnerName");
    /// Creator or creators of the image.
    ///
    /// The creator can be additionally expressed in free-text using the IPTC
    /// Core Creator field. In many countries, the Image Creator must be
    /// attributed in association with any use of the image. The Image Creator,
    /// Copyright Owner, Image Supplier and Licensor may be the same or
    /// different entities.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    IMAGE_CREATOR = Property::internal_text_bag("plus:ImageCreator");
    /// The ID of the creator or creators of the image.
    ///
    /// The creator can be additionally expressed in free-text using the IPTC
    /// Core Creator field. In many countries, the Image Creator must be
    /// attributed in association with any use of the image. The Image Creator,
    /// Copyright Owner, Image Supplier and Licensor may be the same or
    /// different entities.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    IMAGE_CREATOR_ID = Property::internal_text_bag("plus:ImageCreatorID");
    /// The name of the creator or creators of the image.
    ///
    /// The creator can be additionally expressed in free-text using the IPTC
    /// Core Creator field. In many countries, the Image Creator must be
    /// attributed in association with any use of the image. The Image Creator,
    /// Copyright Owner, Image Supplier and Licensor may be the same or
    /// different entities.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    IMAGE_CREATOR_NAME = Property::internal_text_bag("plus:ImageCreatorName");
    /// A person or company that should be contacted to obtain a licence for
    /// using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR = Property::internal_text_bag("plus:Licensor");
    /// The ID of the person or company that should be contacted to obtain a
    /// licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_ID = Property::internal_text_bag("plus:LicensorID");
    /// The name of the person or company that should be contacted to obtain a
    /// licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_NAME = Property::internal_text_bag("plus:LicensorName");
    /// The city of a person or company that should be contacted to obtain a
    /// licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_CITY = Property::internal_text_bag("plus:LicensorCity");
    /// The country of a person or company that should be contacted to obtain a
    /// licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_COUNTRY = Property::internal_text_bag("plus:LicensorCountry");
    /// The email of a person or company that should be contacted to obtain a
    /// licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_EMAIL = Property::internal_text_bag("plus:LicensorEmail");
    /// The extended address of a person or company that should be contacted to
    /// obtain a licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_EXTENDED_ADDRESS = Property::internal_text_bag("plus:LicensorExtendedAddress");
    /// The postal code of a person or company that should be contacted to
    /// obtain a licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_POSTAL_CODE = Property::internal_text_bag("plus:LicensorPostalCode");
    /// The region of a person or company that should be contacted to obtain a
    /// licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_REGION = Property::internal_text_bag("plus:LicensorRegion");
    /// The street address of a person or company that should be contacted to
    /// obtain a licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_STREET_ADDRESS = Property::internal_text_bag("plus:LicensorStreetAddress");
    /// The phone number of a person or company that should be contacted to
    /// obtain a licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_TELEPHONE_1 = Property::internal_text_bag("plus:LicensorTelephone1");
    /// The phone number of a person or company that should be contacted to
    /// obtain a licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_TELEPHONE_2 = Property::internal_text_bag("plus:LicensorTelephone2");
    /// The URL of a person or company that should be contacted to obtain a
    /// licence for using the item or who has licensed the item.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    LICENSOR_URL = Property::internal_text_bag("plus:LicensorURL");
    /// Age of the youngest model pictured in the image, at the time that the
    /// image was made.
    ///
    /// This age should not be displayed to the public on open web portals and
    /// the like. But it may be used by image repositories in a B2B
    /// environment.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    MINOR_MODEL_AGE_DISCLOSURE = Property::internal_text("plus:MinorModelAgeDisclosure");
    /// Optional identifier associated with each Model Release.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    MODEL_RELEASE_ID = Property::internal_text_bag("plus:ModelReleaseID");
    /// Summarizes the availability and scope of model releases authorizing
    /// usage of the likenesses of persons appearing in the photograph.
    ///
    /// It is recommended to apply the PLUS controlled value Unlimited Model
    /// Releases (MR- UMR) very carefully and to check the wording of the model
    /// release thoroughly before applying it.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    MODEL_RELEASE_STATUS = Property::internal_text("plus:ModelReleaseStatus");
    /// Optional identifier associated with each Property Release.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    PROPERTY_RELEASE_ID = Property::internal_text_bag("plus:PropertyReleaseID");
    /// Summarises the availability and scope of property releases authorizing
    /// usage of the properties appearing in the photograph.
    ///
    /// It is recommended to apply the value PR-UPR very carefully and to check
    /// the wording of the property release thoroughly before applying it.
    ///
    /// This is a PLUS version 1.2 property included in the IPTC Extension
    /// schema.
    PROPERTY_RELEASE_STATUS = Property::internal_text("plus:PropertyReleaseStatus");
    /// Contains any necessary copyright notice for claiming the intellectual
    /// property for artwork or an object in the image and should identify the
    /// current owner of the copyright of this work with associated
    /// intellectual property rights.
    ARTWORK_OR_OBJECT_DETAIL_COPYRIGHT_NOTICE = Property::internal_text_bag("Iptc4xmpExt:AOCopyrightNotice");
    /// Contains the name of the artist who has created artwork or an object in
    /// the image.
    ARTWORK_OR_OBJECT_DETAIL_CREATOR = Property::internal_text_bag("Iptc4xmpExt:AOCreator");
    /// Designates the date and optionally the time the artwork or object in
    /// the image was created. This relates to artwork or objects with
    /// associated intellectual property rights.
    ARTWORK_OR_OBJECT_DETAIL_DATE_CREATED = Property::internal_text_bag("Iptc4xmpExt:AODateCreated");
    /// The organisation or body holding and registering the artwork or object
    /// in the image for inventory purposes.
    ARTWORK_OR_OBJECT_DETAIL_SOURCE = Property::internal_text_bag("Iptc4xmpExt:AOSource");
    /// The inventory number issued by the organisation or body holding and
    /// registering the artwork or object in the image.
    ARTWORK_OR_OBJECT_DETAIL_SOURCE_INVENTORY_NUMBER = Property::internal_text_bag("Iptc4xmpExt:AOSourceInvNo");
    /// A reference for the artwork or object in the image.
    ARTWORK_OR_OBJECT_DETAIL_TITLE = Property::internal_text_bag("Iptc4xmpExt:AOTitle");
    /// Name of the city of a location. This element is at the fourth level of
    /// a top-down geographical hierarchy.
    LOCATION_SHOWN_CITY = Property::internal_text_bag("Iptc4xmpExt:LocationShownCity");
    /// The ISO code of a country of a location. This element is at the second
    /// level of a top-down geographical hierarchy.
    ///
    /// Note 1: an implementer would have to derive from the length of the
    /// value string whether this is the country code from the two or three
    /// letter scheme as no explicit indication can be provided.
    LOCATION_SHOWN_COUNTRY_CODE = Property::internal_text_bag("Iptc4xmpExt:LocationShownCountryCode");
    /// The name of a country of a location. This element is at the second
    /// level of a top-down geographical hierarchy.
    LOCATION_SHOWN_COUNTRY_NAME = Property::internal_text_bag("Iptc4xmpExt:LocationShownCountryName");
    /// The name of a subregion of a country - a province or state - of a
    /// location. This element is at the third level of a top-down geographical
    /// hierarchy.
    LOCATION_SHOWN_PROVINCE_OR_STATE = Property::internal_text_bag("Iptc4xmpExt:LocationShownProvinceState");
    /// Name of a sublocation. This sublocation name could either be the name
    /// of a sublocation to a city or the name of a well known location or
    /// (natural) monument outside a city. In the sense of a sublocation to a
    /// city this element is at the fifth level of a top-down geographical
    /// hierarchy.
    LOCATION_SHOWN_SUBLOCATION = Property::internal_text_bag("Iptc4xmpExt:LocationShownSublocation");
    /// The name of a world region of a location. This element is at the first
    /// (topI) level of a top- down geographical hierarchy.
    LOCATION_SHOWN_WORLD_REGION = Property::internal_text_bag("Iptc4xmpExt:LocationShownWorldRegion");
    /// Name of the city of a location. This element is at the fourth level of
    /// a top-down geographical hierarchy.
    LOCATION_CREATED_CITY = Property::internal_text("Iptc4xmpExt:LocationCreatedCity");
    /// The ISO code of a country of a location. This element is at the second
    /// level of a top-down geographical hierarchy.
    ///
    /// Note 1: an implementer would have to derive from the length of the
    /// value string whether this is the country code from the two or three
    /// letter scheme as no explicit indication can be provided.
    LOCATION_CREATED_COUNTRY_CODE = Property::internal_text("Iptc4xmpExt:LocationCreatedCountryCode");
    /// The name of a country of a location. This element is at the second
    /// level of a top-down geographical hierarchy.
    LOCATION_CREATED_COUNTRY_NAME = Property::internal_text("Iptc4xmpExt:LocationCreatedCountryName");
    /// The name of a subregion of a country - a province or state - of a
    /// location. This element is at the third level of a top-down geographical
    /// hierarchy.
    LOCATION_CREATED_PROVINCE_OR_STATE = Property::internal_text("Iptc4xmpExt:LocationCreatedProvinceState");
    /// Name of a sublocation. This sublocation name could either be the name
    /// of a sublocation to a city or the name of a well known location or
    /// (natural) monument outside a city. In the sense of a sublocation to a
    /// city this element is at the fifth level of a top-down geographical
    /// hierarchy.
    LOCATION_CREATED_SUBLOCATION = Property::internal_text("Iptc4xmpExt:LocationCreatedSublocation");
    /// The name of a world region of a location. This element is at the first
    /// (topI) level of a top- down geographical hierarchy.
    LOCATION_CREATED_WORLD_REGION = Property::internal_text("Iptc4xmpExt:LocationCreatedWorldRegion");
    /// A unique identifier created by a registry and applied by the creator of
    /// the item. This value shall not be changed after being applied. This
    /// identifier is linked to a corresponding Registry Organisation
    /// Identifier.
    REGISTRY_ENTRY_CREATED_ITEM_ID = Property::internal_text_bag("Iptc4xmpExt:RegItemId");
    /// An identifier for the registry which issued the corresponding Registry
    /// Image Id.
    REGISTRY_ENTRY_CREATED_ORGANISATION_ID = Property::internal_text_bag("Iptc4xmpExt:RegOrgId");
}
