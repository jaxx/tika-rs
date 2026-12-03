// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.html.HtmlHandler`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use regex::Regex;
use tika_core::error::TikaError;
use tika_core::extractor::embedded_document_util::{
    get_embedded_document_extractor, record_embedded_stream_exception,
};
use tika_core::io::TikaInputStream;
use tika_core::java::java_is_whitespace;
use tika_core::java::net::JavaUrl;
use tika_core::metadata::tika_core_properties::{self as tcp, EmbeddedResourceType};
use tika_core::metadata::{Metadata, Property, geographic, html, http_headers, office};
use tika_core::mime::MediaType;
use tika_core::parser::ParseContext;
use tika_core::sax::{Attributes, ContentHandler, ENDLINE, SaxResult, XhtmlContentHandler};
use tika_parser_datauri_commons::DataURISchemeUtil;

use crate::HtmlMapper;
use crate::dom::Document;

/// `URI_ATTRIBUTES`: the attributes resolved against the base URL.
const URI_ATTRIBUTES: [&str; 4] = ["src", "href", "longdesc", "cite"];

/// `ICBM`: a `<meta name="ICBM">` latitude, longitude pair.
static ICBM: LazyLock<Regex> = LazyLock::new(|| {
    // Java's \s and \d (ASCII), matched in full
    Regex::new(
        r"^[ \t\n\x0B\x0C\r]*(-?[0-9]+\.[0-9]+)[, \t\n\x0B\x0C\r]+(-?[0-9]+\.[0-9]+)[ \t\n\x0B\x0C\r]*$",
    )
    .expect("valid pattern")
});

/// `META_HEADER_MAPPINGS`: `<meta name>`s stored as a Tika property.
fn meta_header_mapping(lc_name: &str) -> Option<&'static Property> {
    Some(match lc_name {
        "author" => &tcp::CREATOR,
        "title" => &tcp::TITLE,
        "subject" => &tcp::SUBJECT,
        "keywords" => &office::KEYWORDS,
        "description" => &tcp::DESCRIPTION,
        _ => return None,
    })
}

/// `StringUtils.isBlank`.
fn is_blank(s: &str) -> bool {
    s.chars().all(java_is_whitespace)
}

/// `String.trim()`.
fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

/// `HtmlHandler.InlineKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InlineKind {
    DataUri,
    Srcdoc,
    Script,
}

/// `HtmlHandler.Inline`: an inline resource of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Inline {
    pub kind: InlineKind,
    pub value: String,
    pub src: Option<String>,
}

/// `HtmlHandler`: turns the downgraded HTML events of a jsoup document
/// into Tika's XHTML: head metadata (`<meta>`, `<title>`, `<base>`,
/// `<link>`), the body through the [`HtmlMapper`], `data:` URIs, `iframe
/// srcdoc`s and (optionally) scripts as embedded documents.
///
/// Java shares the caller's live `Metadata`; here the handler and its
/// [`XhtmlContentHandler`] share a copy, which the parser writes back.
pub(crate) struct HtmlHandler<'a, 'c> {
    mapper: Arc<dyn HtmlMapper>,
    xhtml: XhtmlContentHandler<'a, 'static>,
    metadata: Rc<RefCell<Metadata>>,
    context: &'c mut ParseContext,
    extract_scripts: bool,
    title: String,
    data_uri_scheme_util: DataURISchemeUtil,
    script: String,
    body_level: i32,
    discard_level: i32,
    title_level: i32,
    script_level: i32,
    /// attributes of the outermost `script`
    script_atts: Attributes,
    is_title_set_to_metadata: bool,
    /// set when a `JsoupFilter` runs: inline resources come from the
    /// unfiltered page, emitted at the body's start
    deferred: Option<Vec<Inline>>,
    defer_inline: bool,
}

impl<'a, 'c> HtmlHandler<'a, 'c> {
    /// `new HtmlHandler(mapper, handler, metadata, context, extractScripts)`.
    pub fn new(
        mapper: Arc<dyn HtmlMapper>,
        handler: impl ContentHandler + 'a,
        metadata: Rc<RefCell<Metadata>>,
        context: &'c mut ParseContext,
        extract_scripts: bool,
    ) -> Self {
        // (the constructor's default base URL is set by the parser, before
        // a JsoupFilter runs)
        let xhtml =
            XhtmlContentHandler::with_shared_metadata(handler, Rc::clone(&metadata), Some(context));
        HtmlHandler {
            mapper,
            xhtml,
            metadata,
            context,
            extract_scripts,
            title: String::new(),
            data_uri_scheme_util: DataURISchemeUtil::new(),
            script: String::new(),
            body_level: 0,
            discard_level: 0,
            title_level: 0,
            script_level: 0,
            script_atts: Attributes::new(),
            is_title_set_to_metadata: false,
            deferred: None,
            defer_inline: false,
        }
    }

    fn content_location(&self) -> Option<String> {
        self.metadata
            .borrow()
            .get(&*http_headers::CONTENT_LOCATION)
            .map(str::to_string)
    }

    /// `addHtmlMetadata(name, value)`: a `<meta>` from the head, the name
    /// and value normalised where possible.
    fn add_html_metadata(&mut self, name: &str, value: &str) {
        // the name comes from an attribute: not upper-cased like elements
        if is_blank(name) || is_blank(value) {
            return;
        }
        let mut metadata = self.metadata.borrow_mut();
        if name.eq_ignore_ascii_case("ICBM") {
            match ICBM.captures(value) {
                Some(m) => {
                    metadata.set_str("ICBM", format!("{}, {}", &m[1], &m[2]).as_str());
                    metadata.set(&geographic::LATITUDE, &m[1]);
                    metadata.set(&geographic::LONGITUDE, &m[2]);
                }
                None => metadata.set_str("ICBM", value),
            }
            return;
        }
        if name.eq_ignore_ascii_case(http_headers::CONTENT_TYPE.name()) {
            // don't overwrite Content-Type
            match MediaType::parse(value) {
                Some(t) => metadata.set(&tcp::CONTENT_TYPE_HINT, t.to_string().as_str()),
                None => metadata.set(&tcp::CONTENT_TYPE_HINT, value),
            }
            return;
        }
        // toLowerCase(Locale.US)
        let lc_name = name.to_lowercase();
        match meta_header_mapping(&lc_name) {
            // prefer the title element when it is set already
            Some(_) if lc_name == "title" && self.is_title_set_to_metadata => {
                metadata.add_str(
                    &format!("{}{}", html::PREFIX_HTML_META, tcp::TITLE.name()),
                    value,
                );
            }
            Some(p) if p.is_multi_value_permitted() => metadata.add(p, value),
            Some(p) => metadata.set(p, value),
            None => metadata.add_str(&format!("{}{name}", html::PREFIX_HTML_META), value),
        }
    }

    /// `startElementWithMappedAttributes(name, atts)`.
    fn start_element_with_mapped_attributes(&mut self, name: &str, atts: &Attributes) -> SaxResult {
        if atts.get_length() == 0 {
            return self.xhtml.start_element_named(name);
        }
        let is_object = name == "object";
        let codebase = if is_object {
            match atts.get_value_ns("", "codebase") {
                Some(c) => Some(self.resolve(c)),
                None => self.content_location(),
            }
        } else {
            None
        };
        let mut new_attributes = atts.clone();
        let mut att = 0;
        while att < new_attributes.get_length() {
            let attr_name = new_attributes.get_local_name(att).unwrap_or("").to_string();
            let Some(norm) = self.mapper.map_safe_attribute(name, &attr_name) else {
                new_attributes.remove_attribute(att);
                continue;
            };
            // the remapped name: it may have changed
            new_attributes.set_local_name(att, &norm);
            // relative links resolved (eventually this belongs in the
            // HtmlMapper)
            if URI_ATTRIBUTES.contains(&norm.as_str()) {
                let mut v = new_attributes.get_value(att).unwrap_or("").to_string();
                // a src="data:..." is extracted as an embedded file: not
                // kept here in full
                if norm == "src" && v.starts_with("data:") {
                    v = "data:".to_string();
                }
                let resolved = self.resolve(&v);
                new_attributes.set_value(att, &resolved);
            } else if is_object && norm == "codebase" {
                new_attributes.set_value(att, codebase.as_deref().unwrap_or(""));
            } else if is_object && (norm == "data" || norm == "classid") {
                let v = new_attributes.get_value(att).unwrap_or("").to_string();
                let resolved = resolve_against(codebase.as_deref(), &v);
                new_attributes.set_value(att, &resolved);
            }
            att += 1;
        }
        if name == "img" && new_attributes.get_value_ns("", "alt").is_none() {
            new_attributes.add_attribute("", "alt", "alt", "CDATA", "");
        }
        self.xhtml.start_element_attrs(name, &new_attributes)
    }

    /// The embedded-document extractor's run over `bytes` with `m`; an I/O
    /// failure is recorded on the page (`recordEmbeddedStreamException`)
    /// when `record_io` (else ignored).
    fn parse_embedded(
        &mut self,
        mut tis: TikaInputStream,
        mut m: Metadata,
        record_io: bool,
    ) -> SaxResult {
        let extractor = get_embedded_document_extractor(self.context);
        if !extractor.should_parse_embedded(&m, self.context)? {
            return Ok(());
        }
        match extractor.parse_embedded(&mut tis, &mut self.xhtml, &mut m, self.context, true) {
            Ok(()) => Ok(()),
            Err(e) if e.is_io_exception() => {
                if record_io {
                    record_embedded_stream_exception(
                        &e,
                        &mut self.metadata.borrow_mut(),
                        Some(self.context),
                    );
                }
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// `handleSrcDoc(string)`: an `iframe srcdoc` as an inline HTML
    /// document.
    fn handle_src_doc(&mut self, string: &str) -> SaxResult {
        let mut m = Metadata::new_instance(Some(self.context));
        m.set(
            &tcp::EMBEDDED_RESOURCE_TYPE,
            EmbeddedResourceType::Inline.to_string().as_str(),
        );
        m.set(&http_headers::CONTENT_TYPE, "text/html");
        m.set(&tcp::CONTENT_TYPE_PARSER_OVERRIDE, "text/html");
        // TODO (Java) add metadata about iframe content?
        let tis = TikaInputStream::from_bytes(string.as_bytes().to_vec());
        self.parse_embedded(tis, m, true)
    }

    /// `handleDataURIScheme(string)`: a `data:` URI as an inline document.
    fn handle_data_uri_scheme(&mut self, string: &str) -> SaxResult {
        let data_uri_scheme = match self.data_uri_scheme_util.parse(string) {
            Ok(d) => d,
            // DataURISchemeParseException: swallowed
            Err(TikaError::Tika { .. }) => return Ok(()),
            Err(e) => return Err(e),
        };
        let mut m = Metadata::new_instance(Some(self.context));
        m.set(
            &tcp::EMBEDDED_RESOURCE_TYPE,
            EmbeddedResourceType::Inline.to_string().as_str(),
        );
        if let Some(t) = data_uri_scheme.get_media_type() {
            m.set(&http_headers::CONTENT_TYPE, t.to_string().as_str());
        }
        self.parse_embedded(data_uri_scheme.get_input_stream(), m, true)
    }

    /// `writeScript(scriptText, src)`: a script as a `MACRO` document,
    /// after the `data:` URIs quoted in it.
    fn write_script(&mut self, script_text: &str, src: Option<&str>) -> SaxResult {
        // an attached macro without content is not written
        if script_text.chars().all(java_is_whitespace) {
            return Ok(());
        }
        let mut m = Metadata::new_instance(Some(self.context));
        m.set(
            &tcp::EMBEDDED_RESOURCE_TYPE,
            EmbeddedResourceType::Macro.to_string().as_str(),
        );
        if let Some(src) = src {
            m.set(&html::SCRIPT_SOURCE, src);
        }
        // data: URIs scraped from the script
        for data_uri_scheme in self.data_uri_scheme_util.extract(script_text)? {
            let mut data_uri_metadata = Metadata::new_instance(Some(self.context));
            data_uri_metadata.set(
                &tcp::EMBEDDED_RESOURCE_TYPE,
                EmbeddedResourceType::Inline.to_string().as_str(),
            );
            // Java: getMediaType().toString() on a scheme without one
            let media_type =
                data_uri_scheme
                    .get_media_type()
                    .ok_or_else(|| TikaError::Runtime {
                        class_name: "java.lang.NullPointerException",
                        message: String::new(),
                    })?;
            data_uri_metadata.set(&http_headers::CONTENT_TYPE, media_type.to_string().as_str());
            self.parse_embedded(data_uri_scheme.get_input_stream(), data_uri_metadata, false)?;
        }
        let tis = TikaInputStream::from_bytes(script_text.as_bytes().to_vec());
        self.parse_embedded(tis, m, false)
    }

    /// `deferInline(resources)`: extracts `resources` at the body's start
    /// instead of while traversing.
    pub fn defer_inline(&mut self, resources: Vec<Inline>) {
        self.deferred = Some(resources);
        self.defer_inline = true;
    }

    /// `flushDeferred()`.
    fn flush_deferred(&mut self) -> SaxResult {
        let Some(resources) = self.deferred.take() else {
            return Ok(());
        };
        for r in resources {
            match r.kind {
                InlineKind::DataUri => self.handle_data_uri_scheme(&r.value)?,
                InlineKind::Srcdoc => self.handle_src_doc(&r.value)?,
                InlineKind::Script => self.write_script(&r.value, r.src.as_deref())?,
            }
        }
        Ok(())
    }

    /// `resolve(url)`: against the `Content-Location`.
    fn resolve(&self, url: &str) -> String {
        resolve_against(self.content_location().as_deref(), url)
    }
}

/// `resolve(base, url)`: `url` (trimmed) against `base` with
/// `java.net.URL`'s rules; as given without a base, for a
/// non-hierarchical or pseudo URI, or when either does not parse.
fn resolve_against(base: Option<&str>, url: &str) -> String {
    let url = java_trim(url);
    let lower = url.to_lowercase();
    let Some(base) = base else {
        return url.to_string();
    };
    if ["urn:", "mailto:", "tel:", "data:", "javascript:", "about:"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return url.to_string();
    }
    let Ok(base_url) = JavaUrl::parse(java_trim(base)) else {
        return url.to_string();
    };
    // a relative URL that is only a query, on a base path not ending in
    // '/': java.net.URL would drop the path's last segment
    let path = base_url.get_path();
    let resolved = if url.starts_with('?') && !path.is_empty() && !path.ends_with('/') {
        JavaUrl::from_parts(
            base_url.get_protocol(),
            base_url.get_host(),
            base_url.get_port(),
            &format!("{path}{url}"),
        )
    } else {
        JavaUrl::parse_with_context(Some(&base_url), url)
    };
    resolved.map_or_else(|_| url.to_string(), |u| u.to_external_form())
}

/// `collectInline(document, extractScripts)`: the page's inline resources
/// in document order, as the handler would extract them while traversing
/// it: `data:` URIs in `src`, `iframe srcdoc`s and scripts.
pub(crate) fn collect_inline(document: &Document, extract_scripts: bool) -> Vec<Inline> {
    let mut out = Vec::new();
    for e in document.all_elements() {
        let name = document.element_name(e).unwrap_or("");
        let is_script = name == "script";
        let src = document.attr(e, "src");
        if src.starts_with("data:") && (!is_script || extract_scripts) {
            out.push(Inline {
                kind: InlineKind::DataUri,
                value: src.to_string(),
                src: None,
            });
        }
        if name == "iframe" && !is_blank(document.attr(e, "srcdoc")) {
            out.push(Inline {
                kind: InlineKind::Srcdoc,
                value: document.attr(e, "srcdoc").to_string(),
                src: None,
            });
        }
        if is_script && extract_scripts {
            out.push(Inline {
                kind: InlineKind::Script,
                value: document.data(e),
                src: document.has_attr(e, "src").then(|| src.to_string()),
            });
        }
    }
    out
}

impl ContentHandler for HtmlHandler<'_, '_> {
    fn start_document(&mut self) -> SaxResult {
        self.xhtml.start_document()
    }

    fn start_element(
        &mut self,
        _uri: &str,
        _local: &str,
        name: &str,
        atts: &Attributes,
    ) -> SaxResult {
        if name == "HTML"
            && let Some(lang) = atts.get_value_by_q_name("lang")
        {
            self.metadata
                .borrow_mut()
                .set(&http_headers::CONTENT_LANGUAGE, lang);
        }
        if name == "SCRIPT" {
            self.script_level += 1;
        }
        if name == "TITLE" || self.title_level > 0 {
            self.title_level += 1;
        }
        if name == "BODY" || name == "FRAMESET" || self.body_level > 0 {
            self.body_level += 1;
            if self.body_level == 1 {
                self.flush_deferred()?;
            }
        }
        if self.mapper.is_discard_element(name) || self.discard_level > 0 {
            self.discard_level += 1;
        }
        if self.body_level == 0 && self.discard_level == 0 {
            if name == "META"
                && let Some(content) = atts.get_value_by_q_name("content")
            {
                // TIKA-478: with a name or http-equiv, XHTMLContentHandler
                // writes these in the <head>
                if let Some(equiv) = atts.get_value_by_q_name("http-equiv") {
                    self.add_html_metadata(equiv, content);
                } else if let Some(meta_name) = atts.get_value_by_q_name("name") {
                    self.add_html_metadata(meta_name, content);
                } else if let Some(property) = atts.get_value_by_q_name("property") {
                    // TIKA-983: <meta property="og:xxx" content="yyy" />
                    self.metadata
                        .borrow_mut()
                        .add_str(&format!("{}{property}", html::PREFIX_HTML_META), content);
                }
            } else if name == "BASE"
                && let Some(href) = atts.get_value_by_q_name("href")
            {
                let href = href.to_string();
                self.start_element_with_mapped_attributes("base", atts)?;
                self.xhtml.end_element_named("base")?;
                let resolved = self.resolve(&href);
                self.metadata
                    .borrow_mut()
                    .set(&http_headers::CONTENT_LOCATION, resolved.as_str());
            } else if name == "LINK" {
                self.start_element_with_mapped_attributes("link", atts)?;
                self.xhtml.end_element_named("link")?;
            } else if name == "SCRIPT" {
                self.script_atts = atts.clone();
            }
        }
        if self.body_level > 0
            && self.discard_level == 0
            && let Some(safe) = self.mapper.map_safe_element(name)
        {
            self.start_element_with_mapped_attributes(&safe, atts)?;
        }
        self.title.clear();
        if let Some(value) = atts.get_value_by_q_name("src")
            && value.starts_with("data:")
            && !self.defer_inline
            // not in a script, unless scripts are extracted
            && (self.script_level == 0 || self.extract_scripts)
        {
            let value = value.to_string();
            self.handle_data_uri_scheme(&value)?;
        }
        if name == "IFRAME"
            && !self.defer_inline
            && let Some(src_doc) = atts.get_value_by_q_name("srcdoc")
            && !is_blank(src_doc)
        {
            let src_doc = src_doc.to_string();
            self.handle_src_doc(&src_doc)?;
        }
        Ok(())
    }

    fn end_element(&mut self, _uri: &str, _local: &str, name: &str) -> SaxResult {
        if name == "SCRIPT" {
            self.script_level -= 1;
            if self.script_level == 0 {
                let script_atts = std::mem::take(&mut self.script_atts);
                if script_atts.get_length() > 0 {
                    self.start_element_with_mapped_attributes("script", &script_atts)?;
                    self.xhtml.end_element_named("script")?;
                }
                let src = script_atts.get_value_by_q_name("src");
                if self.extract_scripts && !self.defer_inline {
                    let script = std::mem::take(&mut self.script);
                    self.write_script(&script, src)?;
                }
            }
        }
        if self.body_level > 0 && self.discard_level == 0 {
            match self.mapper.map_safe_element(name) {
                Some(safe) => self.xhtml.end_element_named(&safe)?,
                // TIKA-343: closing block tags (and <br/>) become a newline,
                // unless the mapper maps them to something
                None if ENDLINE.contains(&name.to_lowercase().as_str()) => self.xhtml.newline()?,
                None => {}
            }
        }
        if self.title_level > 0 {
            self.title_level -= 1;
            if self.title_level == 0 && !self.is_title_set_to_metadata {
                self.metadata
                    .borrow_mut()
                    .set(&tcp::TITLE, java_trim(&self.title));
                self.is_title_set_to_metadata = true;
            }
        }
        if self.body_level > 0 {
            self.body_level -= 1;
        }
        if self.discard_level > 0 {
            self.discard_level -= 1;
        }
        Ok(())
    }

    fn end_document(&mut self) -> SaxResult {
        self.flush_deferred()?;
        self.xhtml.end_document()
    }

    fn characters(&mut self, ch: &str) -> SaxResult {
        if self.script_level > 0 && self.extract_scripts && !self.defer_inline {
            self.script.push_str(ch);
        }
        if self.title_level > 0 && self.body_level == 0 {
            self.title.push_str(ch);
        }
        if self.body_level > 0 && self.discard_level == 0 {
            self.xhtml.characters(ch)?;
        }
        Ok(())
    }

    fn ignorable_whitespace(&mut self, ch: &str) -> SaxResult {
        if self.body_level > 0 && self.discard_level == 0 {
            self.xhtml.ignorable_whitespace(ch)?;
        }
        Ok(())
    }
}
