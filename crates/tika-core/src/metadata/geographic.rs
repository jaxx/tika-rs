// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.Geographic`.

use super::Property;

properties! {
    LATITUDE = Property::internal_real("geo:lat");
    LONGITUDE = Property::internal_real("geo:long");
    ALTITUDE = Property::internal_real("geo:alt");
    TIMESTAMP = Property::internal_date("geo:timestamp");
}
