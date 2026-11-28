// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata`.
//!
//! Java's property-constant interfaces (`TikaCoreProperties`, `DublinCore`,
//! ...) are modules of `pub static` [`Property`] constants, e.g.
//! `metadata::dublin_core::TITLE`.

/// Declares `pub static` property constants plus a `register_all()` that
/// forces them, so the registry knows every built-in name (Java registers a
/// whole interface on class init).
macro_rules! properties {
    ($( $(#[$m:meta])* $name:ident = $init:expr; )*) => {
        $(
            $(#[$m])*
            pub static $name: std::sync::LazyLock<$crate::metadata::Property> =
                std::sync::LazyLock::new(|| $init);
        )*
        pub(crate) fn register_all() {
            $( std::sync::LazyLock::force(&$name); )*
        }
    };
}

mod key_prefix;
mod property;
mod reserved;
mod store;
pub mod write_limiter;

pub mod access_permissions;
pub mod dublin_core;
pub mod external_process;
pub mod geographic;
pub mod http_headers;
pub mod office;
pub mod office_open_xml_extended;
pub mod tiff;
pub mod tika_core_properties;
pub mod tika_paged_text;
pub mod xmp;
pub mod xmpdm;

pub use key_prefix::{KeyPrefix, Provenance};
pub use property::{Property, PropertyType, ValueType};
pub use reserved::is_tika_native;
pub use store::{Metadata, MetadataKey};
pub use write_limiter::{
    AcceptAllLimiter, MetadataData, MetadataWriteLimiter, MetadataWriteLimiterFactory,
};

/// Force every built-in constant into the registries (once).
pub(crate) fn ensure_builtins() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        access_permissions::register_all();
        dublin_core::register_all();
        external_process::register_all();
        geographic::register_all();
        tika_paged_text::register_all();
        http_headers::register_all();
        office::register_all();
        office::register_prefixes();
        office_open_xml_extended::register_all();
        tiff::register_all();
        tika_core_properties::register_all();
        xmp::register_all();
        xmpdm::register_all();
    });
}
