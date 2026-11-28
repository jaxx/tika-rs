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

pub mod audio;
pub mod climate_forecast;
pub mod database;
pub mod dwg;
pub mod epub;
pub mod file_system;
pub mod filter;
pub mod font;
pub mod google;
pub mod html;
pub mod icon;
pub mod idml;
pub mod iptc;
pub mod iso19115;
pub mod jupyter;
pub mod machine_metadata;
pub mod mapi;
pub mod message;
pub mod mif;
pub mod mobi;
pub mod office_open_xml_core;
pub mod one_note;
pub mod page_anchoring;
pub mod paged_text;
pub mod pdf;
pub mod photoshop;
pub mod pst;
pub mod quattro_pro;
pub mod quick_time;
pub mod readability_metadata;
pub mod rendering;
pub mod rtf_metadata;
pub mod video;
pub mod warc;
pub mod word_perfect;
pub mod xmp_idq;
pub mod xmp_rights;
pub mod xmpdc;
pub mod xmpmm;
pub mod xmppdf;
pub mod xmptiff;
pub mod zip;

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
        audio::register_all();
        climate_forecast::register_all();
        database::register_all();
        dublin_core::register_all();
        dwg::register_all();
        dwg::register_prefixes();
        epub::register_all();
        external_process::register_all();
        file_system::register_all();
        font::register_all();
        geographic::register_all();
        google::register_all();
        html::register_all();
        html::register_prefixes();
        http_headers::register_all();
        icon::register_all();
        idml::register_all();
        iptc::register_all();
        iso19115::register_all();
        jupyter::register_all();
        machine_metadata::register_all();
        mapi::register_all();
        mapi::register_prefixes();
        message::register_all();
        message::register_prefixes();
        mif::register_all();
        mobi::register_all();
        office::register_all();
        office::register_prefixes();
        office_open_xml_core::register_all();
        office_open_xml_extended::register_all();
        one_note::register_all();
        paged_text::register_all();
        pdf::register_all();
        pdf::register_prefixes();
        photoshop::register_all();
        pst::register_all();
        quattro_pro::register_all();
        quick_time::register_all();
        readability_metadata::register_all();
        rendering::register_all();
        rtf_metadata::register_all();
        rtf_metadata::register_prefixes();
        tiff::register_all();
        tika_core_properties::register_all();
        tika_paged_text::register_all();
        video::register_all();
        warc::register_all();
        word_perfect::register_all();
        xmp::register_all();
        xmp_idq::register_all();
        xmp_rights::register_all();
        xmpdc::register_all();
        xmpdm::register_all();
        xmpmm::register_all();
        xmppdf::register_all();
        xmptiff::register_all();
        zip::register_all();
    });
}
