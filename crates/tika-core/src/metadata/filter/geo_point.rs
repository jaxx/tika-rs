// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.filter.GeoPointMetadataFilter`.

use super::{MetadataFilterBase, base_filter};
use crate::metadata::Metadata;
use crate::metadata::tika_core_properties::{LATITUDE, LONGITUDE};

/// Java `GeoPointMetadataFilter.Config`.
#[derive(Debug, Clone)]
pub struct GeoPointMetadataFilterConfig {
    pub geo_point_field_name: String,
}

impl Default for GeoPointMetadataFilterConfig {
    fn default() -> Self {
        GeoPointMetadataFilterConfig {
            geo_point_field_name: "location".into(),
        }
    }
}

/// With both a latitude and a longitude, sets the geo-point field
/// (default `location`) to `LATITUDE,LONGITUDE`.
#[derive(Debug, Clone)]
pub struct GeoPointMetadataFilter {
    geo_point_field_name: String,
}

impl Default for GeoPointMetadataFilter {
    fn default() -> Self {
        Self::from_config(GeoPointMetadataFilterConfig::default())
    }
}

impl GeoPointMetadataFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_config(config: GeoPointMetadataFilterConfig) -> Self {
        GeoPointMetadataFilter {
            geo_point_field_name: config.geo_point_field_name,
        }
    }

    pub fn set_geo_point_field_name(&mut self, name: impl Into<String>) {
        self.geo_point_field_name = name.into();
    }

    pub fn get_geo_point_field_name(&self) -> &str {
        &self.geo_point_field_name
    }
}

impl MetadataFilterBase for GeoPointMetadataFilter {
    fn filter_metadata(&self, metadata: &mut Metadata) {
        let lat = match metadata.get(&LATITUDE) {
            Some(v) if !v.is_empty() => v.to_string(),
            _ => return,
        };
        let lng = match metadata.get(&LONGITUDE) {
            Some(v) if !v.is_empty() => v.to_string(),
            _ => return,
        };
        // operator-configured, so it may legitimately be a reserved key
        metadata.set_trusted(&self.geo_point_field_name, format!("{lat},{lng}").as_str());
    }
}

base_filter!(
    GeoPointMetadataFilter,
    "org.apache.tika.metadata.filter.GeoPointMetadataFilter"
);
