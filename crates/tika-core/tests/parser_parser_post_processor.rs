// SPDX-License-Identifier: Apache-2.0

//! `ParserPostProcessor` (no Java test): the body text, its summary and
//! its links are recorded, and the caller's handler still gets the events.

use std::collections::BTreeSet;
use std::sync::Arc;

use tika_core::error::TikaError;
use tika_core::io::TikaInputStream;
use tika_core::metadata::Metadata;
use tika_core::mime::MediaType;
use tika_core::parser::{ParseContext, Parser, ParserPostProcessor};
use tika_core::sax::{ContentHandler, ToTextContentHandler, XhtmlContentHandler};

/// Writes `text` as one paragraph of an XHTML body.
struct TextParser {
    text: String,
}

impl Parser for TextParser {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        BTreeSet::from([MediaType::text("plain").unwrap()])
    }

    fn parse(
        &self,
        _tis: &mut TikaInputStream,
        handler: &mut dyn ContentHandler,
        metadata: &mut Metadata,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        let mut xhtml = XhtmlContentHandler::new(handler, metadata);
        xhtml.start_document()?;
        xhtml.element("p", self.text.as_str())?;
        xhtml.end_document()?;
        Ok(())
    }
}

fn post_process(text: &str) -> (Result<(), TikaError>, Metadata, String) {
    let parser = ParserPostProcessor::new(Arc::new(TextParser {
        text: text.to_string(),
    }));
    let mut metadata = Metadata::new();
    let mut handler = ToTextContentHandler::new();
    let result = parser.parse(
        &mut TikaInputStream::from_bytes(Vec::new()),
        &mut handler,
        &mut metadata,
        &mut ParseContext::new(),
    );
    (result, metadata, handler.as_string())
}

#[test]
fn records_fulltext_summary_and_outlinks() {
    let text = "see http://tika.apache.org and ftp://x.org/f now";
    let (result, metadata, seen) = post_process(text);
    result.unwrap();
    assert_eq!(Some(format!("{text}\n").as_str()), metadata.get("fulltext"));
    assert_eq!(metadata.get("fulltext"), metadata.get("summary"));
    assert_eq!(
        vec!["http://tika.apache.org", "ftp://x.org/f"],
        metadata.get_values("outlinks")
    );
    // the caller's handler gets the whole document, head included
    assert!(seen.ends_with(&format!("\n{text}\n")), "{seen:?}");
    assert_eq!(
        Some("org.apache.tika.parser.ParserPostProcessor"),
        Some(
            ParserPostProcessor::new(Arc::new(TextParser {
                text: String::new()
            }))
            .class_name()
        )
    );
}

#[test]
fn summary_is_the_first_500_utf16_units() {
    let (result, metadata, _) = post_process(&"a".repeat(600));
    result.unwrap();
    assert_eq!(Some("a".repeat(500).as_str()), metadata.get("summary"));
    assert_eq!(601, metadata.get("fulltext").unwrap().len());
    // a pair the 500th unit would split is left out
    let (_, metadata, _) = post_process(&format!("{}😀b", "a".repeat(499)));
    assert_eq!(Some("a".repeat(499).as_str()), metadata.get("summary"));
    assert!(metadata.get_values("outlinks").is_empty());
}

#[test]
fn the_body_write_limit_fails_the_parse() {
    // Java's BodyContentHandler() stops at 100 000 characters
    let (result, metadata, _) = post_process(&"a".repeat(100_001));
    assert!(matches!(
        result,
        Err(TikaError::WriteLimitReached {
            write_limit: 100_000
        })
    ));
    assert_eq!(None, metadata.get("fulltext"));
}
