// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.MAPI`.
//!
//! Properties that typically appear in MSG/PST message format files.

use std::sync::LazyLock;

use super::{KeyPrefix, Property};

pub const PREFIX_MAPI_META: &str = "mapi:";
pub const PREFIX_MAPI_ATTACH_META: &str = "mapi:attach:";
pub const PREFIX_MAPI_PROPERTY: &str = "mapi:property:";

pub static PROPERTY: LazyLock<KeyPrefix> =
    LazyLock::new(|| KeyPrefix::file("mapi:property:", "MAPI named properties"));

pub(crate) fn register_prefixes() {
    LazyLock::force(&PROPERTY);
}

properties! {
    /// MAPI message class. What type of .msg/MAPI file is it? This is
    /// normalized via "mapi_message_classes.properties
    MESSAGE_CLASS = Property::internal_text("mapi:message-class");
    /// MAPI message class. What type of .msg/MAPI file is it? This is the raw
    /// value that is retrieved from the underlying chunk
    MESSAGE_CLASS_RAW = Property::internal_text("mapi:message-class-raw");
    SENT_BY_SERVER_TYPE = Property::internal_text("mapi:sent-by-server-type");
    FROM_REPRESENTING_NAME = Property::internal_text("mapi:from-representing-name");
    FROM_REPRESENTING_EMAIL = Property::internal_text("mapi:from-representing-email");
    SUBMISSION_ACCEPTED_AT_TIME = Property::internal_date("mapi:msg-submission-accepted-at-time");
    CLIENT_SUBMIT_TIME = Property::internal_date("mapi:msg-client-submit-time");
    MESSAGE_DELIVERY_TIME = Property::internal_date("mapi:message-delivery-time");
    CREATION_TIME = Property::internal_date("mapi:creation-time");
    LAST_MODIFICATION_TIME = Property::internal_date("mapi:last-modification-time");
    SUBMISSION_ID = Property::internal_text("mapi:msg-submission-id");
    INTERNET_MESSAGE_ID = Property::internal_text("mapi:internet-message-id");
    INTERNET_REFERENCES = Property::internal_text_bag("mapi:internet-references");
    CONVERSATION_TOPIC = Property::internal_text("mapi:conversation-topic");
    CONVERSATION_INDEX = Property::internal_text("mapi:conversation-index");
    IN_REPLY_TO_ID = Property::internal_text("mapi:in-reply-to-id");
    RECIPIENTS_STRING = Property::internal_text("mapi:recipients-string");
    IMPORTANCE = Property::internal_integer("mapi:importance");
    PRIORTY = Property::internal_integer("mapi:priority");
    IS_FLAGGED = Property::internal_boolean("mapi:is-flagged");
    BODY_TYPES_PROCESSED = Property::internal_text_bag("mapi:body-types-processed");
    ATTACH_LONG_PATH_NAME = Property::internal_text("mapi:attach:long-path-name");
    ATTACH_LONG_FILE_NAME = Property::internal_text("mapi:attach:long-file-name");
    ATTACH_FILE_NAME = Property::internal_text("mapi:attach:file-name");
    ATTACH_CONTENT_ID = Property::internal_text("mapi:attach:content-id");
    ATTACH_CONTENT_LOCATION = Property::internal_text("mapi:attach:content-location");
    ATTACH_DISPLAY_NAME = Property::internal_text("mapi:attach:display-name");
    ATTACH_EXTENSION = Property::internal_text("mapi:attach:extension");
    ATTACH_MIME = Property::internal_text("mapi:attach:mime");
    ATTACH_LANGUAGE = Property::internal_text("mapi:attach:language");
    /// PidTagAttachFlags (0x3714) — indicates which body formats might
    /// reference this attachment. Bit 1 (0x1) = ATT_INVISIBLE_IN_HTML Bit 2
    /// (0x2) = ATT_INVISIBLE_IN_RTF Bit 3 (0x4) = ATT_RENDERED_IN_BODY
    ATTACH_FLAGS = Property::internal_integer("mapi:attach:flags");
    /// PidTagAttachmentHidden (0x7FFE) — indicates whether this attachment is
    /// hidden from the end user. Inline images typically have this set to
    /// true.
    ATTACH_HIDDEN = Property::internal_boolean("mapi:attach:hidden");
}
