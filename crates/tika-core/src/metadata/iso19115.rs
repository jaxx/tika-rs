// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.ISO19115`.
//!
//! Keys extracted from ISO 19139/19115 geographic metadata documents by
//! `GeographicInformationParser` (via the Apache SIS/GeoAPI object model).
//! Namespaced `iso19115:` + kebab-case (TIKA-4816 rename batch): the original
//! spellings were this parser's own ad hoc coinages (bare PascalCase, a few
//! with a stray trailing space, a trailing hyphen, or a trailing `-->`)
//! predating curated `Property` constants -- the old literal spellings are
//! bridged forward by `LegacyKeyMigrationFilter`'s migration table.
//!
//! All but `PARENT_METADATA_TITLE` and `METADATA_IDENTIFIER_CODE` are BAG:
//! each is written from a loop over a repeatable ISO 19139 element, so these
//! can legitimately repeat.

use super::Property;

properties! {
    CHARACTER_SET = Property::external_text_bag("iso19115:character-set");
    CONTACT_ROLE = Property::external_text_bag("iso19115:contact-role");
    CONTACT_PARTY_NAME = Property::external_text_bag("iso19115:contact-party-name");
    CITATION_DATE = Property::external_text_bag("iso19115:citation-date");
    CITED_RESPONSIBLE_PARTY_ROLE = Property::external_text_bag("iso19115:cited-responsible-party-role");
    CITED_RESPONSIBLE_PARTY_NAME = Property::external_text_bag("iso19115:cited-responsible-party-name");
    CITED_RESPONSIBLE_PARTY_ORGANIZATION_NAME = Property::external_text_bag("iso19115:cited-responsible-party-organization-name");
    CITED_RESPONSIBLE_PARTY_POSITION_NAME = Property::external_text_bag("iso19115:cited-responsible-party-position-name");
    CITED_RESPONSIBLE_PARTY_EMAIL = Property::external_text_bag("iso19115:cited-responsible-party-email");
    IDENTIFICATION_INFO_STATUS = Property::external_text_bag("iso19115:identification-info-status");
    RESOURCE_FORMAT_SPECIFICATION_ALTERNATIVE_TITLE = Property::external_text_bag("iso19115:resource-format-specification-alternative-title");
    IDENTIFICATION_INFO_TOPIC_CATEGORY = Property::external_text_bag("iso19115:identification-info-topic-category");
    THESAURUS_NAME_DATE = Property::external_text_bag("iso19115:thesaurus-name-date");
    ACCESS_CONSTRAINTS = Property::external_text_bag("iso19115:access-constraints");
    OTHER_CONSTRAINTS = Property::external_text_bag("iso19115:other-constraints");
    USE_CONSTRAINTS = Property::external_text_bag("iso19115:use-constraints");
    GEOGRAPHIC_IDENTIFIER_CODE = Property::external_text_bag("iso19115:geographic-identifier-code");
    GEOGRAPHIC_IDENTIFIER_AUTHORITY_TITLE = Property::external_text_bag("iso19115:geographic-identifier-authority-title");
    GEOGRAPHIC_IDENTIFIER_AUTHORITY_ALTERNATIVE_TITLE = Property::external_text_bag("iso19115:geographic-identifier-authority-alternative-title");
    GEOGRAPHIC_IDENTIFIER_AUTHORITY_DATE = Property::external_text_bag("iso19115:geographic-identifier-authority-date");
    DISTRIBUTION_FORMAT_SPECIFICATION_ALTERNATIVE_TITLE = Property::external_text_bag("iso19115:distribution-format-specification-alternative-title");
    DISTRIBUTOR_CONTACT = Property::external_text_bag("iso19115:distributor-contact");
    DISTRIBUTOR_ORGANIZATION_NAME = Property::external_text_bag("iso19115:distributor-organization-name");
    TRANSFER_OPTIONS_ONLINE_LINKAGE = Property::external_text_bag("iso19115:transfer-options-online-linkage");
    TRANSFER_OPTIONS_ONLINE_PROTOCOL = Property::external_text_bag("iso19115:transfer-options-online-protocol");
    TRANSFER_OPTIONS_ONLINE_PROFILE = Property::external_text_bag("iso19115:transfer-options-online-profile");
    TRANSFER_OPTIONS_ONLINE_NAME = Property::external_text_bag("iso19115:transfer-options-online-name");
    TRANSFER_OPTIONS_ONLINE_DESCRIPTION = Property::external_text_bag("iso19115:transfer-options-online-description");
    TRANSFER_OPTIONS_ONLINE_FUNCTION = Property::external_text_bag("iso19115:transfer-options-online-function");
    DATE_INFO = Property::external_text_bag("iso19115:date-info");
    METADATA_RESOURCE_SCOPE = Property::external_text_bag("iso19115:metadata-resource-scope");
    /// Single-valued: read from one `Citation`, not a loop.
    PARENT_METADATA_TITLE = Property::external_text("iso19115:parent-metadata-title");
    /// Single-valued: read from one `Identifier`, not a loop.
    METADATA_IDENTIFIER_CODE = Property::external_text("iso19115:metadata-identifier-code");
    METADATA_STANDARD_TITLE = Property::external_text_bag("iso19115:metadata-standard-title");
    METADATA_STANDARD_EDITION = Property::external_text_bag("iso19115:metadata-standard-edition");
}
