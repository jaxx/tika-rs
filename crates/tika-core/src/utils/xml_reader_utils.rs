// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.XMLReaderUtils`: the SAX parsing seam.
//!
//! Only the SAX side is ported so far. The parser is
//! [`crate::java::xml::sax_parser`] (the JDK's Xerces as
//! `SecureSAXParserFactory` configures it); there is no pool to size, and
//! no user-supplied `SAXParser` in the context. DOM builders, StAX and
//! transformer factories wait for their first user.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::TikaError;
use crate::java::xml::sax_parser;
use crate::parser::ParseContext;
use crate::sax::{Attributes, ContentHandler, EntityResolver, OfflineEntityResolver};

/// `DEFAULT_POOL_SIZE` (no pool here).
pub const DEFAULT_POOL_SIZE: i32 = 10;
/// `DEFAULT_MAX_ENTITY_EXPANSIONS` (unused since Tika 4.2).
pub const DEFAULT_MAX_ENTITY_EXPANSIONS: i32 = 20;
/// `DEFAULT_NUM_REUSES` (no pool here).
pub const DEFAULT_NUM_REUSES: i32 = 100;

static HAS_WARNED_ENTITY_LIMIT: AtomicBool = AtomicBool::new(false);

/// `parseSAX(InputStream, ContentHandler, ParseContext)`: parses the
/// stream, external entities answered offline (Java wraps the handler in
/// an `OfflineContentHandler`), references recorded on the context's
/// [`ParseRecord`](crate::parser::ParseRecord).
pub fn parse_sax(
    stream: &mut dyn Read,
    handler: &mut dyn ContentHandler,
    context: Option<&ParseContext>,
) -> Result<(), TikaError> {
    parse_sax_with(stream, handler, OfflineEntityResolver::new(context))
}

/// [`parse_sax`] with the offline resolver made beforehand: for handlers
/// that hold the `ParseContext` themselves during the parse.
pub fn parse_sax_with(
    stream: &mut dyn Read,
    handler: &mut dyn ContentHandler,
    mut resolver: OfflineEntityResolver,
) -> Result<(), TikaError> {
    let mut data = Vec::new();
    stream.read_to_end(&mut data).map_err(TikaError::Io)?;
    parse_sax_bytes(&data, handler, &mut resolver)
}

/// Parses a document already in memory, asking `resolver` for external
/// entities.
pub fn parse_sax_bytes(
    data: &[u8],
    handler: &mut dyn ContentHandler,
    resolver: &mut dyn EntityResolver,
) -> Result<(), TikaError> {
    sax_parser::parse(data, handler, resolver)
}

/// `getAttrValue(localName, atts)`: the value of the first attribute with
/// that local name.
pub fn get_attr_value<'a>(local_name: &str, atts: &'a Attributes) -> Option<&'a str> {
    (0..atts.get_length())
        .find(|&i| atts.get_local_name(i) == Some(local_name))
        .and_then(|i| atts.get_value(i))
}

/// `getMaxEntityExpansions()`: `-1`, Tika sets no limit of its own; the
/// secure-processing limits apply. Deprecated in Java.
pub fn get_max_entity_expansions() -> i32 {
    -1
}

/// `setMaxEntityExpansions(n)`: a no-op that warns once. Deprecated in
/// Java.
pub fn set_max_entity_expansions(_max_entity_expansions: i32) {
    if !HAS_WARNED_ENTITY_LIMIT.swap(true, Ordering::Relaxed) {
        log::warn!(
            "setMaxEntityExpansions is ignored since 4.2.0; the JAXP provider's \
             secure-processing limits apply"
        );
    }
}
