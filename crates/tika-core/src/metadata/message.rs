// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Message`.
//!
//! A collection of Message related property names.
//!
//! See also `Office`'s MAPI-specific properties.

use std::sync::LazyLock;

use super::{KeyPrefix, Property};

pub const MESSAGE_PREFIX: &str = "message:";
pub const MULTIPART_PREFIX: &str = "multipart:";
pub const MESSAGE_RAW_HEADER_PREFIX: &str = "message:raw-header:";

pub static RAW_HEADER: LazyLock<KeyPrefix> = LazyLock::new(|| {
    KeyPrefix::file(
        "message:raw-header:",
        "RFC822 / Outlook raw email header names",
    )
});

pub(crate) fn register_prefixes() {
    LazyLock::force(&RAW_HEADER);
}

properties! {
    MESSAGE_RECIPIENT_ADDRESS = Property::internal_text_bag("message:recipient-address");
    MESSAGE_FROM = Property::internal_text_bag("message:from");
    MESSAGE_TO = Property::internal_text_bag("message:to");
    MESSAGE_CC = Property::internal_text_bag("message:cc");
    MESSAGE_BCC = Property::internal_text_bag("message:bcc");
    MULTIPART_SUBTYPE = Property::internal_text("multipart:subtype");
    MULTIPART_BOUNDARY = Property::internal_text("multipart:boundary");
    /// Where possible, this records the value from the name field. Even in
    /// MAPI messages, though, this can be an email address.
    MESSAGE_FROM_NAME = Property::internal_text_bag("message:from-name");
    /// Where possible, this records the value from the name field. Even in
    /// MAPI messages, though, this can be a name.
    ///
    /// Note that the value may also be an X400/x500 Exchange format:
    /// /o=ExchangeLabs/ou=Exchange Administrative
    /// Group/cn=Recipients/cn=someone.or.other
    MESSAGE_FROM_EMAIL = Property::internal_text_bag("message:from-email");
    /// In Outlook messages, there are sometimes separate fields for "to-name"
    /// and "to-display-name" name.
    MESSAGE_TO_NAME = Property::internal_text_bag("message:to-name");
    MESSAGE_TO_DISPLAY_NAME = Property::internal_text_bag("message:to-display-name");
    /// Where possible, this records the email value in the to field. Even in
    /// MAPI messages, though, this can be a name.
    ///
    /// Note that the value may also be an X400/x500 Exchange format:
    /// /o=ExchangeLabs/ou=Exchange Administrative
    /// Group/cn=Recipients/cn=someone.or.other
    MESSAGE_TO_EMAIL = Property::internal_text_bag("message:to-email");
    /// In Outlook messages, there are sometimes separate fields for "cc-name"
    /// and "cc-display-name" name.
    MESSAGE_CC_NAME = Property::internal_text_bag("message:cc-name");
    MESSAGE_CC_DISPLAY_NAME = Property::internal_text_bag("message:cc-display-name");
    /// Where possible, this records the email value in the cc field. Even in
    /// MAPI messages, though, this can be a name.
    ///
    /// Note that the value may also be an X400/x500 Exchange format:
    /// /o=ExchangeLabs/ou=Exchange Administrative
    /// Group/cn=Recipients/cn=someone.or.other
    MESSAGE_CC_EMAIL = Property::internal_text_bag("message:cc-email");
    /// In Outlook messages, there are sometimes separate fields for "bcc-name"
    /// and "bcc-display-name" name.
    MESSAGE_BCC_NAME = Property::internal_text_bag("message:bcc-name");
    MESSAGE_BCC_DISPLAY_NAME = Property::internal_text_bag("message:bcc-display-name");
    /// Where possible, this records the email value in the bcc field. Even in
    /// MAPI messages, though, this can be a name.
    ///
    /// Note that the value may also be an X400/x500 Exchange format:
    /// /o=ExchangeLabs/ou=Exchange Administrative
    /// Group/cn=Recipients/cn=someone.or.other
    MESSAGE_BCC_EMAIL = Property::internal_text_bag("message:bcc-email");
}
