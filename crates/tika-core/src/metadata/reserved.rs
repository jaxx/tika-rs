// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.ReservedNamespaces`.

use super::tika_core_properties::{LEGACY_TIKA_META_PREFIX, TIKA_META_PREFIX};

/// Whether `name` is in Tika's own namespace (`tk:` or legacy `X-TIKA:`).
pub fn is_tika_native(name: &str) -> bool {
    name.starts_with(TIKA_META_PREFIX) || name.starts_with(LEGACY_TIKA_META_PREFIX)
}
