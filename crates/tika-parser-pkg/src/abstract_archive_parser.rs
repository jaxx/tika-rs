// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.pkg.AbstractArchiveParser`'s static
//! helpers: an entry's metadata and its `<div class="embedded">` marker.
//! (The encoding-detector base is unused by the archive parsers.)

use tika_core::error::TikaError;
use tika_core::java::time::{Instant, LocalDateTime, ZoneOffset};
use tika_core::metadata::tika_core_properties as tcp;
use tika_core::metadata::{Metadata, Property, file_system, http_headers};
use tika_core::parser::ParseContext;
use tika_core::sax::{Attributes, XhtmlContentHandler};
use tika_core::utils::tika_dates;

/// `handleEntryMetadata(name, createAt, modifiedAt, size, xhtml,
/// context)`: the entry's metadata (file-system times, size, name and
/// internal path, `\` as `/`), and an empty `<div class="embedded"
/// id="name">` when it has a name. Times are epoch milliseconds.
pub fn handle_entry_metadata(
    name: Option<&str>,
    create_at: Option<i64>,
    modified_at: Option<i64>,
    size: Option<i64>,
    xhtml: &mut XhtmlContentHandler<'_, '_>,
    context: &ParseContext,
) -> Result<Metadata, TikaError> {
    let mut entrydata = Metadata::new_instance(Some(context));
    // entry times are file-system times, never the embedded document's own dates
    set_instant(&mut entrydata, &file_system::CREATED, create_at);
    set_instant(&mut entrydata, &file_system::MODIFIED, modified_at);
    if let Some(size) = size {
        entrydata.set(&http_headers::CONTENT_LENGTH, size.to_string().as_str());
    }
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        let name = name.replace('\\', "/");
        entrydata.set(&tcp::RESOURCE_NAME_KEY, name.as_str());
        entrydata.set(&tcp::INTERNAL_PATH, name.as_str());
        let mut attributes = Attributes::new();
        attributes.add_attribute("", "class", "class", "CDATA", "embedded");
        attributes.add_attribute("", "id", "id", "CDATA", &name);
        xhtml.start_element_attrs("div", &attributes)?;
        xhtml.end_element_named("div")?;
    }
    Ok(entrydata)
}

/// `setInstant(metadata, property, date)`: set when inside Tika's year
/// bounds.
pub fn set_instant(metadata: &mut Metadata, property: &Property, date_millis: Option<i64>) {
    if let Some(millis) = date_millis {
        let instant = Instant::of_epoch_milli(millis);
        if tika_dates::in_year_bounds(instant) {
            metadata.set_date(property, instant);
        }
    }
}

/// `setLocalTime(metadata, property, LocalDateTime)`: a zoneless
/// `yyyy-MM-dd'T'HH:mm:ss`, when inside Tika's year bounds. (The `Date`
/// overload, which resolves in the JVM's default zone, waits on a
/// default-zone notion in tika-core; only the ZIP and ARJ parsers use it.)
pub fn set_local_time(metadata: &mut Metadata, property: &Property, local: Option<LocalDateTime>) {
    if let Some(local) = local
        && tika_dates::in_year_bounds(local.to_instant(ZoneOffset::UTC))
    {
        metadata.set(
            property,
            format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                local.year(),
                local.month(),
                local.day(),
                local.hour(),
                local.minute(),
                local.second()
            )
            .as_str(),
        );
    }
}
