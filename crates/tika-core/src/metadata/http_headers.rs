// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.HttpHeaders`.

use super::Property;

properties! {
    CONTENT_ENCODING = Property::internal_text("Content-Encoding");
    CONTENT_LANGUAGE = Property::internal_text("Content-Language");
    CONTENT_LENGTH = Property::internal_text("Content-Length");
    CONTENT_LOCATION = Property::internal_text("Content-Location");
    CONTENT_DISPOSITION = Property::internal_text("Content-Disposition");
    CONTENT_MD5 = Property::internal_text("Content-MD5");
    CONTENT_TYPE = Property::internal_text("Content-Type");
    LOCATION = Property::internal_text("Location");
}
