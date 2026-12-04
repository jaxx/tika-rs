// SPDX-License-Identifier: Apache-2.0

//! Port of `Readability.java`, Tika's Java port of Mozilla's
//! Readability.js (Copyright (c) 2010 Arc90 Inc and Copyright (c)
//! 2010-2026 Mozilla and Contributors, Apache License 2.0).
//!
//! Methods keep upstream's names and order so an upstream diff maps onto
//! this file. Like upstream, [`Readability::parse`] changes the document it
//! is given: pass a clone to keep the original.
//!
//! Java's regexes run with ASCII-only case folding (`CASE_INSENSITIVE`
//! without `UNICODE_CASE`): their letters are in `(?i-u:...)` groups. Its
//! `String.length()` counts UTF-16 units: [`utf16_len`].

use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use tika_jsoup::{Document, NodeId};

use crate::article::Article;
use crate::dom::{attr, by_tag, first_by_tag, has_element_parent, is, is_text};
use crate::js_compat::{
    self, NS, S, WS_CHARS, WS_RUN, lower, parse_int, split_length, trim, truthy, truthy_number,
};
use crate::mini_json::{self, Value};
use crate::readability_options::ReadabilityOptions;

const FLAG_STRIP_UNLIKELYS: u32 = 0x1;
const FLAG_WEIGHT_CLASSES: u32 = 0x2;
const FLAG_CLEAN_CONDITIONALLY: u32 = 0x4;

const DEFAULT_TAGS_TO_SCORE: &[&str] = &["section", "h2", "h3", "h4", "h5", "h6", "p", "td", "pre"];

/// Java's `$` (no `MULTILINE`): the end, or before a final line
/// terminator.
const JAVA_END: &str = r"(?:\r\n|[\n\r\x{85}\x{2028}\x{2029}])?\z";

/// Java's `.`: any character but a line terminator.
const JAVA_DOT: &str = r"[^\n\r\x{85}\x{2028}\x{2029}]";

fn re(p: &str) -> Regex {
    Regex::new(p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

// NOTE: unlikelyCandidates and okMaybeItsACandidate are shared with
// Readerable.
pub(crate) static UNLIKELY_CANDIDATES: LazyLock<Regex> = LazyLock::new(|| {
    re(
        "(?i-u:-ad-|ai2html|banner|breadcrumbs|combx|comment|community|cover-wrap|disqus|extra|footer|gdpr|header|legends|menu|related|remark|replies|rss|shoutbox|sidebar|\
        skyscraper|social|sponsor|supplemental|ad-break|agegate|pagination|pager|popup|yom-remote)",
    )
});
pub(crate) static OK_MAYBE_ITS_A_CANDIDATE: LazyLock<Regex> =
    LazyLock::new(|| re("(?i-u:and|article|body|column|content|main|mathjax|shadow)"));
static POSITIVE: LazyLock<Regex> = LazyLock::new(|| {
    re("(?i-u:article|body|content|entry|hentry|h-entry|main|page|pagination|post|text|blog|story)")
});
static NEGATIVE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        "(?i-u:-ad-|hidden| hid |^hid |banner|combx|comment|com-|contact|footer|gdpr|masthead|media|meta|outbrain|promo|related|scroll|share|shoutbox|\
         sidebar|skyscraper|sponsor|shopping|tags|widget)|(?i-u:^hid| hid){JAVA_END}"
    ))
});
static BYLINE: LazyLock<Regex> =
    LazyLock::new(|| re("(?i-u:byline|author|dateline|writtenby|p-author)"));
static NORMALIZE: LazyLock<Regex> = LazyLock::new(|| re(&format!("{}{{2,}}", *S)));
static VIDEOS: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        "//(?i-u:www\\.)?(?:(?:(?i-u:dailymotion|youtube|youtube-nocookie|player\\.vimeo|v\\.qq|bilibili)|(?i-u:live){JAVA_DOT}(?i-u:bilibili))(?i-u:\\.com)\
         |(?i-u:(archive|upload\\.wikimedia)\\.org|player\\.twitch\\.tv))"
    ))
});
static SHARE_ELEMENTS: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i-u:(\b|_)(share|sharedaddy)(\b|_))"));
static TOKENIZE: LazyLock<Regex> = LazyLock::new(|| re("[^0-9A-Za-z_]+"));
static WHITESPACE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^{}*\z", *S)));
static HAS_CONTENT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"{}\z", *NS)));
static HASH_URL: LazyLock<Regex> = LazyLock::new(|| re(&format!("^#{JAVA_DOT}")));
static SRCSET_URL: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"({ns}+)({s}+[0-9.]+[xw])?({s}*(?:,|\z))",
        s = *S,
        ns = *NS
    ))
});
static B64_DATA_URL: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        "^(?i-u:data):{s}*([^{WS_CHARS};,]+){s}*;{s}*(?i-u:base64){s}*,",
        s = *S
    ))
});
static COMMAS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"[\x{002C}\x{060C}\x{FE50}\x{FE10}\x{FE11}\x{2E41}\x{2E34}\x{2E32}\x{FF0C}]")
});
// upstream's alternation binds ^ and $ to the first and last alternatives
// only
static JSON_LD_ARTICLE_TYPES: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        "^Article|AdvertiserContentArticle|NewsArticle|AnalysisNewsArticle|AskPublicNewsArticle|BackgroundNewsArticle|OpinionNewsArticle|",
        "ReportageNewsArticle|ReviewNewsArticle|Report|SatiricalArticle|ScholarlyArticle|MedicalScholarlyArticle|SocialMediaPosting|",
        r"BlogPosting|LiveBlogPosting|DiscussionForumPosting|TechArticle|APIReference\z",
    ))
});
static AD_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(ad(vertising|vertisement)?|pub(licité)?|werb(ung)?|广告|Реклама|Anuncio)\z")
});
static LOADING_WORDS: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^((loading|正在加载|Загрузка|chargement|cargando)(…|\.\.\.)?)\z"));
static IMAGE_EXT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i-u:\.(jpg|jpeg|png|webp))"));
static SRCSET_LIKE: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"\.(jpg|jpeg|png|webp){}+[0-9]", *S)));
static SRC_LIKE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^{s}*{ns}+\.(jpg|jpeg|png|webp){ns}*{s}*\z",
        s = *S,
        ns = *NS
    ))
});
static SENTENCE_END: LazyLock<Regex> = LazyLock::new(|| re(r"\.( |\z)"));
static CDATA: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"^{s}*<!\[CDATA\[|\]\]>{s}*\z", s = *S)));
static SCHEMA_DOT_ORG: LazyLock<Regex> = LazyLock::new(|| re(r"^https?://schema\.org/?\z"));
static ESCAPED_ENTITY: LazyLock<Regex> = LazyLock::new(|| re("&(quot|amp|apos|lt|gt);"));
static NUMERIC_ENTITY: LazyLock<Regex> =
    LazyLock::new(|| re("(?i-u:&#(?:x([0-9a-f]+)|([0-9]+));)"));
static META_PROPERTY: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        "{s}*(?i-u:(article|dc|dcterm|og|twitter)){s}*:{s}*(?i-u:(author|creator|description|published_time|title|site_name)){s}*",
        s = *S
    ))
});
static META_NAME: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^{s}*(?:(?i-u:(dc|dcterm|og|twitter|parsely|weibo:(article|webpage))){s}*[-.:]{s}*)?(?i-u:(author|creator|pub-date|description|title|site_name)){s}*\z",
        s = *S
    ))
});

const TITLE_SEPARATORS: &str = r"\|\-–—\\/>»";
static TITLE_SEPARATOR: LazyLock<Regex> =
    LazyLock::new(|| re(&format!("{s}[{TITLE_SEPARATORS}]{s}", s = *S)));
static TITLE_HIERARCHICAL_SEPARATOR: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"{s}[\\/>»]{s}", s = *S)));
static TITLE_FIRST_PART: LazyLock<Regex> =
    LazyLock::new(|| re(&format!("^[^{TITLE_SEPARATORS}]*[{TITLE_SEPARATORS}]")));
static ASCII_WS_RUN: LazyLock<Regex> = LazyLock::new(|| re("[\\t\\n\\x0C\\r ]+"));

const UNLIKELY_ROLES: &[&str] = &[
    "menu",
    "menubar",
    "complementary",
    "navigation",
    "alert",
    "alertdialog",
    "dialog",
];
const DIV_TO_P_ELEMS: &[&str] = &[
    "blockquote",
    "dl",
    "div",
    "img",
    "ol",
    "p",
    "pre",
    "table",
    "ul",
];
const ALTER_TO_DIV_EXCEPTIONS: &[&str] = &["div", "article", "section", "p", "ol", "ul"];
const PRESENTATIONAL_ATTRIBUTES: &[&str] = &[
    "align",
    "background",
    "bgcolor",
    "border",
    "cellpadding",
    "cellspacing",
    "frame",
    "hspace",
    "rules",
    "style",
    "valign",
    "vspace",
];
const DEPRECATED_SIZE_ATTRIBUTE_ELEMS: &[&str] = &["table", "th", "td", "hr", "pre"];
// canvas, iframe, svg and video are phrasing content but tend to be removed
// when put into paragraphs
const PHRASING_ELEMS: &[&str] = &[
    "abbr", "audio", "b", "bdo", "br", "button", "cite", "code", "data", "datalist", "dfn", "em",
    "embed", "i", "img", "input", "kbd", "label", "mark", "math", "meter", "noscript", "object",
    "output", "progress", "q", "ruby", "samp", "script", "select", "small", "span", "strong",
    "sub", "sup", "textarea", "time", "var", "wbr",
];
const CLASSES_TO_PRESERVE: &[&str] = &["page"];
const TEXTISH_TAGS: &[&str] = &[
    "blockquote",
    "dl",
    "div",
    "img",
    "ol",
    "p",
    "pre",
    "table",
    "ul",
    "span",
    "li",
    "td",
];

/// The length of `s` in UTF-16 units (Java's `String.length()`).
pub(crate) fn utf16_len(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

/// `ReadabilityLimitException`: a configured size or work limit was
/// exceeded; the document was not processed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadabilityLimitError(pub String);

impl fmt::Display for ReadabilityLimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReadabilityLimitError {}

type Result<T> = std::result::Result<T, ReadabilityLimitError>;

/// `removeNodes`'s filter.
type NodeFilter<'f, 'd> = dyn FnMut(&mut Readability<'d>, NodeId) -> Result<bool> + 'f;

/// The metadata `getArticleMetadata` and `getJsonLd` gather (Java: maps
/// with these keys).
#[derive(Debug, Clone, Default)]
struct Meta {
    title: Option<String>,
    byline: Option<String>,
    excerpt: Option<String>,
    site_name: Option<String>,
    published_time: Option<String>,
}

/// A TypeError upstream, or JSON the browser rejects: a JSON-LD script
/// that throws is abandoned.
struct Abandon;

impl From<ReadabilityLimitError> for Abandon {
    fn from(_: ReadabilityLimitError) -> Self {
        // Java catches every RuntimeException around a script, the limit
        // exception included; the next text read fails again
        Abandon
    }
}

/// Mozilla's Readability over one document.
pub struct Readability<'d> {
    doc: &'d mut Document,
    document_uri: Option<String>,
    base_uri: Option<String>,
    article_title: Option<String>,
    article_byline: Option<String>,
    article_dir: Option<String>,
    article_lang: Option<String>,
    attempts: Vec<(NodeId, usize)>,
    metadata: Meta,

    max_elems_to_parse: usize,
    max_text_scanned: u64,
    text_scanned: u64,
    nb_top_candidates: usize,
    char_threshold: usize,
    classes_to_preserve: Vec<String>,
    keep_classes: bool,
    disable_json_ld: bool,
    allowed_video_regex: Regex,
    link_density_modifier: f64,

    flags: u32,

    // upstream's node.readability and table._readabilityDataTable expando
    // properties
    scores: HashMap<NodeId, f64>,
    data_tables: HashMap<NodeId, bool>,
}

impl<'d> Readability<'d> {
    /// Readability with the default options.
    pub fn new(doc: &'d mut Document) -> Self {
        Self::with_options(doc, &ReadabilityOptions::new())
    }

    pub fn with_options(doc: &'d mut Document, options: &ReadabilityOptions) -> Self {
        let mut preserve: Vec<String> = CLASSES_TO_PRESERVE.iter().map(|s| s.to_string()).collect();
        preserve.extend(options.get_classes_to_preserve().iter().cloned());
        let document_uri = Some(
            options
                .get_document_uri()
                .unwrap_or(doc.location())
                .to_string(),
        );
        let base_uri = compute_base_uri(doc, document_uri.as_deref());
        Readability {
            doc,
            document_uri,
            base_uri,
            article_title: None,
            article_byline: None,
            article_dir: None,
            article_lang: None,
            attempts: Vec::new(),
            metadata: Meta::default(),
            max_elems_to_parse: options.get_max_elems_to_parse(),
            max_text_scanned: options.get_max_text_scanned(),
            text_scanned: 0,
            nb_top_candidates: options.get_nb_top_candidates(),
            char_threshold: options.get_char_threshold(),
            classes_to_preserve: preserve,
            keep_classes: options.is_keep_classes(),
            disable_json_ld: options.is_disable_json_ld(),
            allowed_video_regex: options
                .get_allowed_video_regex()
                .cloned()
                .unwrap_or_else(|| VIDEOS.clone()),
            link_density_modifier: options.get_link_density_modifier(),
            flags: FLAG_STRIP_UNLIKELYS | FLAG_WEIGHT_CLASSES | FLAG_CLEAN_CONDITIONALLY,
            scores: HashMap::new(),
            data_tables: HashMap::new(),
        }
    }

    /// DOM `textContent`, charged against `max_text_scanned`.
    fn text_content(&mut self, n: NodeId) -> Result<String> {
        let t = crate::dom::text_content(self.doc, n);
        self.text_scanned += utf16_len(&t) as u64;
        if self.max_text_scanned > 0 && self.text_scanned > self.max_text_scanned {
            return Err(ReadabilityLimitError(format!(
                "Aborting parsing document; more than {} characters of text scanned",
                self.max_text_scanned
            )));
        }
        Ok(t)
    }

    /// The characters of text read so far (UTF-16 units).
    pub fn text_scanned(&self) -> u64 {
        self.text_scanned
    }

    /// Run any post-process modifications to article content as necessary.
    fn post_process_content(&mut self, article_content: NodeId) -> Result<()> {
        // Readability cannot open relative uris so we convert them to
        // absolute uris.
        self.fix_relative_uris(article_content)?;
        self.simplify_nested_elements(article_content)?;
        if !self.keep_classes {
            self.clean_classes(article_content);
        }
        Ok(())
    }

    /// Iterates backwards over a static node list, removing each node
    /// `filter_fn` accepts (or every node when it is `None`).
    fn remove_nodes(
        &mut self,
        node_list: &[NodeId],
        mut filter_fn: Option<&mut NodeFilter<'_, 'd>>,
    ) -> Result<()> {
        for &node in node_list.iter().rev() {
            if self.doc.parent(node).is_some() {
                let remove = match filter_fn.as_mut() {
                    None => true,
                    Some(f) => f(self, node)?,
                };
                if remove {
                    self.doc.remove(node);
                }
            }
        }
        Ok(())
    }

    fn replace_node_tags(&mut self, node_list: &[NodeId], new_tag_name: &str) {
        for &node in node_list {
            self.set_node_tag(node, new_tag_name);
        }
    }

    /// Removes the class="" attribute from every element in the given
    /// subtree, except those that match CLASSES_TO_PRESERVE and the
    /// classesToPreserve option.
    fn clean_classes(&mut self, root: NodeId) {
        for node in self.doc.elements_under(root) {
            let cls = attr(self.doc, node, "class").unwrap_or("").to_string();
            let mut class_name = String::new();
            for c in WS_RUN.split(&cls) {
                if self.classes_to_preserve.iter().any(|p| p == c) {
                    if !class_name.is_empty() {
                        class_name.push(' ');
                    }
                    class_name.push_str(c);
                }
            }
            if class_name.is_empty() {
                self.doc.remove_attr(node, "class");
            } else {
                self.doc.set_attr(node, "class", &class_name);
            }
        }
    }

    /// Converts each `<a>` and `<img>` uri in the given element to an
    /// absolute URI, ignoring #ref URIs.
    fn fix_relative_uris(&mut self, article_content: NodeId) -> Result<()> {
        for link in by_tag(self.doc, article_content, &["a"]) {
            let Some(href) = attr(self.doc, link, "href").map(str::to_string) else {
                continue;
            };
            if href.is_empty() {
                continue;
            }
            // Remove links with javascript: URIs, since they won't work
            // after scripts have been removed from the page.
            if href.starts_with("javascript:") {
                let children = self.doc.children(link);
                if children.len() == 1 && is_text(self.doc, children[0]) {
                    let text = self.text_content(link)?;
                    let node = self.doc.create_text(&text);
                    self.doc.replace_with(link, node);
                } else {
                    let container = self.doc.create_element("span");
                    while let Some(c) = self.doc.first_child(link) {
                        self.doc.append_child(container, c);
                    }
                    self.doc.replace_with(link, container);
                }
            } else {
                let absolute = self.to_absolute_uri(&href);
                self.doc.set_attr(link, "href", &absolute);
            }
        }

        let media_tags = ["img", "picture", "figure", "video", "audio", "source"];
        for media in by_tag(self.doc, article_content, &media_tags) {
            let src = attr(self.doc, media, "src").map(str::to_string);
            let poster = attr(self.doc, media, "poster").map(str::to_string);
            let srcset = attr(self.doc, media, "srcset").map(str::to_string);
            if let Some(src) = src.filter(|s| !s.is_empty()) {
                let absolute = self.to_absolute_uri(&src);
                self.doc.set_attr(media, "src", &absolute);
            }
            if let Some(poster) = poster.filter(|s| !s.is_empty()) {
                let absolute = self.to_absolute_uri(&poster);
                self.doc.set_attr(media, "poster", &absolute);
            }
            if let Some(srcset) = srcset.filter(|s| !s.is_empty()) {
                let replaced = SRCSET_URL.replace_all(&srcset, |m: &regex::Captures| {
                    format!(
                        "{}{}{}",
                        self.to_absolute_uri(&m[1]),
                        m.get(2).map_or("", |g| g.as_str()),
                        &m[3]
                    )
                });
                let replaced = replaced.into_owned();
                self.doc.set_attr(media, "srcset", &replaced);
            }
        }
        Ok(())
    }

    fn to_absolute_uri(&self, uri: &str) -> String {
        // Leave hash links alone if the base URI matches the document URI:
        if self.base_uri.is_some() && self.base_uri == self.document_uri && uri.starts_with('#') {
            return uri.to_string();
        }
        js_compat::resolve_url(self.base_uri.as_deref(), uri).unwrap_or_else(|| uri.to_string())
    }

    fn simplify_nested_elements(&mut self, article_content: NodeId) -> Result<()> {
        let mut node = Some(article_content);
        while let Some(n) = node {
            if self.doc.parent(n).is_some()
                && (is(self.doc, n, "div") || is(self.doc, n, "section"))
                && !(truthy(attr(self.doc, n, "id"))
                    && self.doc.attr(n, "id").starts_with("readability"))
            {
                if self.is_element_without_content(n)? {
                    node = self.remove_and_get_next(n);
                    continue;
                } else if self.has_single_tag_inside_element(n, "div")?
                    || self.has_single_tag_inside_element(n, "section")?
                {
                    let child = self.doc.element_child(n, 0).expect("a single child");
                    for (k, v) in self.doc.element_attrs(n).to_vec() {
                        self.doc.set_attr(child, &k, &v);
                    }
                    self.doc.replace_with(n, child);
                    node = Some(child);
                    continue;
                }
            }
            node = get_next_node(self.doc, n, false);
        }
        Ok(())
    }

    /// Get the article title as an H1.
    fn get_article_title(&mut self) -> Result<String> {
        let mut cur_title = self.document_title()?;
        let orig_title = cur_title.clone();

        let mut title_had_hierarchical_separators = false;

        // If there's a separator in the title, first remove the final part
        if TITLE_SEPARATOR.is_match(&cur_title) {
            title_had_hierarchical_separators = TITLE_HIERARCHICAL_SEPARATOR.is_match(&cur_title);
            let last = TITLE_SEPARATOR
                .find_iter(&orig_title)
                .last()
                .map_or(0, |m| m.start());
            cur_title = orig_title[..last].to_string();

            // If the resulting title is too short, remove the first part
            // instead:
            if word_count(&cur_title) < 3 {
                cur_title = TITLE_FIRST_PART.replacen(&orig_title, 1, "").into_owned();
            }
        } else if cur_title.contains(": ") {
            // Check if we have an heading containing this exact string, so
            // we could assume it's the full title.
            let trimmed_title = trim(&cur_title).to_string();
            let mut matched = false;
            for heading in by_tag(self.doc, Document::ROOT, &["h1", "h2"]) {
                if trim(&self.text_content(heading)?) == trimmed_title {
                    matched = true;
                    break;
                }
            }

            // If we don't, let's extract the title out of the original
            // title string.
            if !matched {
                let last_colon = orig_title.rfind(':').map_or(0, |i| i + 1);
                cur_title = orig_title[last_colon..].to_string();
                let first_colon = orig_title.find(':').unwrap_or(0);

                // If the title is now too short, try the first colon
                // instead:
                if word_count(&cur_title) < 3 {
                    cur_title = orig_title[first_colon + 1..].to_string();
                    // But if we have too many words before the colon
                    // there's something weird with the titles and the H
                    // tags so let's just use the original title instead
                } else if word_count(&orig_title[..first_colon]) > 5 {
                    cur_title = orig_title.clone();
                }
            }
        } else {
            let len = utf16_len(&cur_title);
            if !(15..=150).contains(&len) {
                let h_ones = by_tag(self.doc, Document::ROOT, &["h1"]);
                if h_ones.len() == 1 {
                    cur_title = self.get_inner_text(h_ones[0], true)?;
                }
            }
        }

        cur_title = NORMALIZE.replace_all(trim(&cur_title), " ").into_owned();
        // If we now have 4 words or fewer as our title, and either no
        // 'hierarchical' separators (\, /, > or ») were found in the
        // original title or we decreased the number of words by more than
        // 1 word, use the original title.
        let cur_title_word_count = word_count(&cur_title);
        if cur_title_word_count <= 4
            && (!title_had_hierarchical_separators
                || cur_title_word_count + 1
                    != word_count(&TITLE_SEPARATOR.replace_all(&orig_title, "")))
        {
            cur_title = orig_title;
        }

        Ok(cur_title)
    }

    /// DOM `document.title`, trimmed.
    fn document_title(&mut self) -> Result<String> {
        let Some(title) = first_by_tag(self.doc, Document::ROOT, "title") else {
            return Ok(String::new());
        };
        let mut sb = String::new();
        for child in self.doc.children(title).to_vec() {
            if is_text(self.doc, child) {
                sb.push_str(&self.text_content(child)?);
            }
        }
        // strip and collapse ASCII whitespace (Java: `replaceAll("^ | $",
        // "")`, whose `$` also matches before a final line terminator)
        let collapsed = ASCII_WS_RUN.replace_all(&sb, " ");
        let mut s: &str = collapsed.strip_prefix(' ').unwrap_or(&collapsed);
        let stripped;
        if let Some(t) = s.strip_suffix(' ') {
            s = t;
        } else if let Some(last) = s.chars().last()
            && matches!(last, '\u{85}' | '\u{2028}' | '\u{2029}')
            && s[..s.len() - last.len_utf8()].ends_with(' ')
        {
            let cut = s.len() - last.len_utf8() - 1;
            stripped = format!("{}{last}", &s[..cut]);
            s = &stripped;
        }
        Ok(trim(s).to_string())
    }

    /// Prepare the HTML document for readability to scrape it. This
    /// includes things like stripping javascript, CSS, and handling
    /// terrible markup.
    fn prep_document(&mut self) -> Result<()> {
        // Remove all style tags in head
        let styles = by_tag(self.doc, Document::ROOT, &["style"]);
        self.remove_nodes(&styles, None)?;

        if let Some(body) = self.doc.body() {
            self.replace_brs(body)?;
        }

        let fonts = by_tag(self.doc, Document::ROOT, &["font"]);
        self.replace_node_tags(&fonts, "span");
        Ok(())
    }

    /// Finds the next node, starting from the given node, and ignoring
    /// whitespace in between. If the given node is an element, the same
    /// node is returned.
    fn next_node(&mut self, node: Option<NodeId>) -> Result<Option<NodeId>> {
        let mut next = node;
        while let Some(n) = next
            && !self.doc.is_element(n)
            && WHITESPACE.is_match(&self.text_content(n)?)
        {
            next = self.doc.next_sibling(n);
        }
        Ok(next)
    }

    /// Replaces 2 or more successive `<br>` elements with a single `<p>`.
    /// Whitespace between `<br>` elements are ignored.
    fn replace_brs(&mut self, elem: NodeId) -> Result<()> {
        for br in by_tag(self.doc, elem, &["br"]) {
            let mut next = self.doc.next_sibling(br);

            // Whether 2 or more <br> elements have been found and replaced
            // with a <p> block.
            let mut replaced = false;

            // If we find a <br> chain, remove the <br>s until we hit
            // another node or non-whitespace. This leaves behind the first
            // <br> in the chain (which will be replaced with a <p> later).
            loop {
                next = self.next_node(next)?;
                match next {
                    Some(n) if is(self.doc, n, "br") => {
                        replaced = true;
                        let br_sibling = self.doc.next_sibling(n);
                        self.doc.remove(n);
                        next = br_sibling;
                    }
                    _ => break,
                }
            }

            // If we removed a <br> chain, replace the remaining <br> with a
            // <p>. Add all sibling nodes as children of the <p> until we
            // hit another <br> chain.
            if replaced {
                let p = self.doc.create_element("p");
                self.doc.replace_with(br, p);

                let mut next = self.doc.next_sibling(p);
                while let Some(n) = next {
                    // If we've hit another <br><br>, we're done adding
                    // children to this <p>.
                    if is(self.doc, n, "br") {
                        let after = self.doc.next_sibling(n);
                        let next_elem = self.next_node(after)?;
                        if next_elem.is_some_and(|e| is(self.doc, e, "br")) {
                            break;
                        }
                    }

                    if !is_phrasing_content(self.doc, n) {
                        break;
                    }

                    // Otherwise, make this node a child of the new <p>.
                    let sibling = self.doc.next_sibling(n);
                    self.doc.append_child(p, n);
                    next = sibling;
                }

                while let Some(last) = self.doc.last_child(p)
                    && self.is_whitespace(last)?
                {
                    self.doc.remove(last);
                }

                if let Some(parent) = self.doc.parent(p)
                    && is(self.doc, parent, "p")
                {
                    self.set_node_tag(parent, "div");
                }
            }
        }
        Ok(())
    }

    /// Renames in place, as upstream does under JSDOMParser, so scores stay
    /// attached.
    fn set_node_tag(&mut self, node: NodeId, tag: &str) -> NodeId {
        self.doc.rename(node, &lower(tag));
        node
    }

    /// Prepare the article node for display. Clean out any inline styles,
    /// iframes, forms, strip extraneous `<p>` tags, etc.
    fn prep_article(&mut self, article_content: NodeId) -> Result<()> {
        self.clean_styles(article_content);

        // Check for data tables before we continue, to avoid removing items
        // in those tables, which will often be isolated even though
        // they're visually linked to other content-ful elements (text,
        // images, etc.).
        self.mark_data_tables(article_content);

        self.fix_lazy_images(article_content);

        // Clean out junk from the article content
        self.clean_conditionally(article_content, "form")?;
        self.clean_conditionally(article_content, "fieldset")?;
        self.clean(article_content, "object")?;
        self.clean(article_content, "embed")?;
        self.clean(article_content, "footer")?;
        self.clean(article_content, "link")?;
        self.clean(article_content, "aside")?;

        // Clean out elements with little content that have "share" in
        // their id/class combinations from final top candidates, which
        // means we don't remove the top candidates even they have "share".
        let share_element_threshold = ReadabilityOptions::DEFAULT_CHAR_THRESHOLD;

        for top_candidate in self.doc.element_children(article_content) {
            self.clean_matched_nodes(top_candidate, &mut |s, node, match_string| {
                Ok(SHARE_ELEMENTS.is_match(match_string)
                    && utf16_len(&s.text_content(node)?) < share_element_threshold)
            })?;
        }

        self.clean(article_content, "iframe")?;
        self.clean(article_content, "input")?;
        self.clean(article_content, "textarea")?;
        self.clean(article_content, "select")?;
        self.clean(article_content, "button")?;
        self.clean_headers(article_content)?;

        // Do these last as the previous stuff may have removed junk that
        // will affect these
        self.clean_conditionally(article_content, "table")?;
        self.clean_conditionally(article_content, "ul")?;
        self.clean_conditionally(article_content, "div")?;

        // replace H1 with H2 as H1 should be only title that is displayed
        // separately
        let h1s = by_tag(self.doc, article_content, &["h1"]);
        self.replace_node_tags(&h1s, "h2");

        // Remove extra paragraphs
        let ps = by_tag(self.doc, article_content, &["p"]);
        self.remove_nodes(
            &ps,
            Some(&mut |s: &mut Self, paragraph| {
                // At this point, nasty iframes have been removed; only
                // embedded video ones remain.
                let content_element_count =
                    by_tag(s.doc, paragraph, &["img", "embed", "object", "iframe"]).len();
                Ok(content_element_count == 0 && s.get_inner_text(paragraph, false)?.is_empty())
            }),
        )?;

        for br in by_tag(self.doc, article_content, &["br"]) {
            let after = self.doc.next_sibling(br);
            let next = self.next_node(after)?;
            if next.is_some_and(|n| is(self.doc, n, "p")) {
                self.doc.remove(br);
            }
        }

        // Remove single-cell tables
        for table in by_tag(self.doc, article_content, &["table"]) {
            let tbody = if self.has_single_tag_inside_element(table, "tbody")? {
                self.doc.first_element_child(table).expect("a single child")
            } else {
                table
            };
            if self.has_single_tag_inside_element(tbody, "tr")? {
                let row = self.doc.first_element_child(tbody).expect("a single child");
                if self.has_single_tag_inside_element(row, "td")? {
                    let cell = self.doc.first_element_child(row).expect("a single child");
                    let all_phrasing = self
                        .doc
                        .children(cell)
                        .iter()
                        .all(|&c| is_phrasing_content(self.doc, c));
                    let cell = self.set_node_tag(cell, if all_phrasing { "p" } else { "div" });
                    if self.doc.parent(table).is_some() {
                        self.doc.replace_with(table, cell);
                    }
                }
            }
        }
        Ok(())
    }

    /// Initialize a node with the readability object. Also checks the
    /// className/id for special names to add to its score.
    fn initialize_node(&mut self, node: NodeId) {
        let mut score = match self.doc.element_name(node).unwrap_or("") {
            "div" => 5.0,
            "pre" | "td" | "blockquote" => 3.0,
            "address" | "ol" | "ul" | "dl" | "dd" | "dt" | "li" | "form" => -3.0,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "th" => -5.0,
            _ => 0.0,
        };
        score += f64::from(self.get_class_weight(node));
        self.scores.insert(node, score);
    }

    fn score(&self, e: NodeId) -> f64 {
        self.scores[&e]
    }

    fn remove_and_get_next(&mut self, node: NodeId) -> Option<NodeId> {
        let next_node = get_next_node(self.doc, node, true);
        self.doc.remove(node);
        next_node
    }

    /// Checks whether an element node contains a valid byline.
    fn is_valid_byline(&mut self, node: NodeId, match_string: &str) -> Result<bool> {
        let rel = attr(self.doc, node, "rel").map(str::to_string);
        let itemprop = attr(self.doc, node, "itemprop").map(str::to_string);
        let byline_length = utf16_len(trim(&self.text_content(node)?));

        Ok((rel.as_deref() == Some("author")
            || itemprop.is_some_and(|i| i.contains("author"))
            || BYLINE.is_match(match_string))
            && byline_length > 0
            && byline_length < 100)
    }

    /// Using a variety of metrics (content score, classname, element
    /// types), find the content that is most likely to be the stuff a user
    /// wants to read. Then return it wrapped up in a div.
    fn grab_article(&mut self) -> Result<Option<NodeId>> {
        // upstream's `page !== null` is true for its no-argument call
        let is_paging = true;

        // We can't grab an article if we don't have a page!
        let Some(page) = self.doc.body() else {
            return Ok(None);
        };

        // upstream round-trips page.innerHTML; a clone keeps the exact tree
        let page_cache = self.doc.deep_clone(page);

        loop {
            let strip_unlikely_candidates = self.flag_is_active(FLAG_STRIP_UNLIKELYS);

            // First, node prepping. Trash nodes that look cruddy (like ones
            // with the class name "comment", etc), and turn divs into P
            // tags where they have been used inappropriately (as in, where
            // they contain no other block level elements.)
            let mut elements_to_score: Vec<NodeId> = Vec::new();
            let mut node = self.doc.first_element_child(Document::ROOT);

            let mut should_remove_title_header = true;

            while let Some(n) = node {
                if is(self.doc, n, "html") {
                    self.article_lang = attr(self.doc, n, "lang").map(str::to_string);
                }

                let match_string = match_string(self.doc, n);

                if !is_probably_visible(self.doc, n) {
                    node = self.remove_and_get_next(n);
                    continue;
                }

                // User is not able to see elements applied with both
                // "aria-modal = true" and "role = dialog"
                if attr(self.doc, n, "aria-modal") == Some("true")
                    && attr(self.doc, n, "role") == Some("dialog")
                {
                    node = self.remove_and_get_next(n);
                    continue;
                }

                // If we don't have a byline yet check to see if this node
                // is a byline; if it is store the byline and remove the
                // node.
                if !truthy(self.article_byline.as_deref())
                    && !truthy(self.metadata.byline.as_deref())
                    && self.is_valid_byline(n, &match_string)?
                {
                    // Find child node matching [itemprop="name"] and use
                    // that if it exists for a more accurate author name
                    // byline
                    let end_of_search_marker_node = get_next_node(self.doc, n, true);
                    let mut next = get_next_node(self.doc, n, false);
                    let mut item_prop_name_node = None;
                    while let Some(x) = next
                        && next != end_of_search_marker_node
                    {
                        if attr(self.doc, x, "itemprop").is_some_and(|i| i.contains("name")) {
                            item_prop_name_node = Some(x);
                            break;
                        }
                        next = get_next_node(self.doc, x, false);
                    }
                    let byline = self.text_content(item_prop_name_node.unwrap_or(n))?;
                    self.article_byline = Some(trim(&byline).to_string());
                    node = self.remove_and_get_next(n);
                    continue;
                }

                if should_remove_title_header && self.header_duplicates_title(n)? {
                    should_remove_title_header = false;
                    node = self.remove_and_get_next(n);
                    continue;
                }

                // Remove unlikely candidates
                if strip_unlikely_candidates {
                    if UNLIKELY_CANDIDATES.is_match(&match_string)
                        && !OK_MAYBE_ITS_A_CANDIDATE.is_match(&match_string)
                        && !has_ancestor_tag(self.doc, n, "table", 0, None)
                        && !has_ancestor_tag(self.doc, n, "code", 0, None)
                        && !is(self.doc, n, "body")
                        && !is(self.doc, n, "a")
                    {
                        node = self.remove_and_get_next(n);
                        continue;
                    }

                    if attr(self.doc, n, "role").is_some_and(|r| UNLIKELY_ROLES.contains(&r)) {
                        node = self.remove_and_get_next(n);
                        continue;
                    }
                }

                // Remove DIV, SECTION, and HEADER nodes without any
                // content(e.g. text, image, video, or iframe).
                if matches!(
                    self.doc.element_name(n),
                    Some("div" | "section" | "header" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
                ) && self.is_element_without_content(n)?
                {
                    node = self.remove_and_get_next(n);
                    continue;
                }

                if self
                    .doc
                    .element_name(n)
                    .is_some_and(|name| DEFAULT_TAGS_TO_SCORE.contains(&name))
                {
                    elements_to_score.push(n);
                }

                let mut n = n;
                // Turn all divs that don't have children block level
                // elements into p's
                if is(self.doc, n, "div") {
                    // Put phrasing content into paragraphs.
                    self.wrap_phrasing_runs(n)?;

                    // Sites like http://mobile.slate.com encloses each
                    // paragraph with a DIV element. DIVs with only a P
                    // element inside and no text content can be safely
                    // converted into plain P elements to avoid confusing
                    // the scoring algorithm with DIVs with are, in
                    // practice, paragraphs.
                    if self.has_single_tag_inside_element(n, "p")?
                        && self.get_link_density(n)? < 0.25
                    {
                        let new_node = self.doc.element_child(n, 0).expect("a single child");
                        self.doc.replace_with(n, new_node);
                        n = new_node;
                        elements_to_score.push(n);
                    } else if !has_child_block_element(self.doc, n) {
                        n = self.set_node_tag(n, "p");
                        elements_to_score.push(n);
                    }
                }
                node = get_next_node(self.doc, n, false);
            }

            // Loop through all paragraphs, and assign a score to them based
            // on how content-y they look. Then add their score to their
            // parent node. A score is determined by things like number of
            // commas, class names, etc.
            let mut candidates: Vec<NodeId> = Vec::new();
            for element_to_score in elements_to_score {
                if !has_element_parent(self.doc, element_to_score) {
                    continue;
                }

                // If this paragraph is less than 25 characters, don't even
                // count it.
                let inner_text = self.get_inner_text(element_to_score, true)?;
                let inner_len = utf16_len(&inner_text);
                if inner_len < 25 {
                    continue;
                }

                // Exclude nodes with no ancestor.
                let ancestors = get_node_ancestors(self.doc, element_to_score, 5);
                if ancestors.is_empty() {
                    continue;
                }

                let mut content_score = 0.0;

                // Add a point for the paragraph itself as a base.
                content_score += 1.0;

                // Add points for any commas within this paragraph.
                content_score += split_length(&inner_text, &COMMAS) as f64;

                // For every 100 characters in this paragraph, add another
                // point. Up to 3 points.
                content_score += (inner_len as f64 / 100.0).floor().min(3.0);

                // Initialize and score ancestors.
                for (level, &ancestor) in ancestors.iter().enumerate() {
                    if ancestor == Document::ROOT || !has_element_parent(self.doc, ancestor) {
                        continue;
                    }

                    if !self.scores.contains_key(&ancestor) {
                        self.initialize_node(ancestor);
                        candidates.push(ancestor);
                    }

                    // Node score divider:
                    // - parent:             1 (no division)
                    // - grandparent:        2
                    // - great grandparent+: ancestor level * 3
                    let score_divider = match level {
                        0 => 1.0,
                        1 => 2.0,
                        _ => level as f64 * 3.0,
                    };
                    *self.scores.get_mut(&ancestor).expect("initialized") +=
                        content_score / score_divider;
                }
            }

            // After we've calculated scores, loop through all of the
            // possible candidate nodes we found and find the one with the
            // highest score.
            let mut top_candidates: Vec<NodeId> = Vec::new();
            for candidate in candidates {
                // Scale the final candidates score based on link density.
                // Good content should have a relatively small link density
                // (5% or less) and be mostly unaffected by this operation.
                let candidate_score =
                    self.score(candidate) * (1.0 - self.get_link_density(candidate)?);
                self.scores.insert(candidate, candidate_score);

                for t in 0..self.nb_top_candidates {
                    let a_top_candidate = top_candidates.get(t).copied();

                    if a_top_candidate.is_none_or(|a| candidate_score > self.score(a)) {
                        top_candidates.insert(t, candidate);
                        if top_candidates.len() > self.nb_top_candidates {
                            top_candidates.pop();
                        }
                        break;
                    }
                }
            }

            let mut top_candidate = top_candidates.first().copied();
            let mut needed_to_create_top_candidate = false;
            let mut parent_of_top_candidate: Option<NodeId>;

            // If we still have no top candidate, just use the body as a
            // last resort. We also have to copy the body node so it is
            // something we can modify.
            let top = match top_candidate {
                Some(tc) if !is(self.doc, tc, "body") => {
                    let mut tc = tc;
                    // Find a better top candidate node if it contains (at
                    // least three) nodes which belong to `topCandidates`
                    // array and whose scores are quite closed with current
                    // `topCandidate` node.
                    let mut alternative_candidate_ancestors: Vec<Vec<NodeId>> = Vec::new();
                    for &other in top_candidates.iter().skip(1) {
                        if self.score(other) / self.score(tc) >= 0.75 {
                            alternative_candidate_ancestors
                                .push(get_node_ancestors(self.doc, other, 0));
                        }
                    }
                    const MINIMUM_TOP_CANDIDATES: usize = 3;
                    if alternative_candidate_ancestors.len() >= MINIMUM_TOP_CANDIDATES {
                        parent_of_top_candidate = self.doc.parent(tc);
                        while !is_body(self.doc, parent_of_top_candidate) {
                            let p = parent_of_top_candidate.expect("not the top");
                            let mut lists_containing_this_ancestor = 0;
                            for list in &alternative_candidate_ancestors {
                                if lists_containing_this_ancestor >= MINIMUM_TOP_CANDIDATES {
                                    break;
                                }
                                if list.contains(&p) {
                                    lists_containing_this_ancestor += 1;
                                }
                            }
                            if lists_containing_this_ancestor >= MINIMUM_TOP_CANDIDATES {
                                tc = p;
                                break;
                            }
                            parent_of_top_candidate = self.doc.parent(p);
                        }
                    }
                    if !self.scores.contains_key(&tc) {
                        self.initialize_node(tc);
                    }

                    // Because of our bonus system, parents of candidates
                    // might have scores themselves. They get half of the
                    // node. There won't be nodes with higher scores than our
                    // topCandidate, but if we see the score going *up* in
                    // the first few steps up the tree, that's a decent sign
                    // that there might be more content lurking in other
                    // places that we want to unify in. The sibling stuff
                    // below does some of that - but only if we've looked
                    // high enough up the DOM tree.
                    parent_of_top_candidate = self.doc.parent(tc);
                    let mut last_score = self.score(tc);
                    // The scores shouldn't get too low.
                    let score_threshold = last_score / 3.0;
                    while !is_body(self.doc, parent_of_top_candidate) {
                        let p = parent_of_top_candidate.expect("not the top");
                        if !self.scores.contains_key(&p) {
                            parent_of_top_candidate = self.doc.parent(p);
                            continue;
                        }
                        let parent_score = self.score(p);
                        if parent_score < score_threshold {
                            break;
                        }
                        if parent_score > last_score {
                            // Alright! We found a better parent to use.
                            tc = p;
                            break;
                        }
                        last_score = self.score(p);
                        parent_of_top_candidate = self.doc.parent(p);
                    }

                    // If the top candidate is the only child, use parent
                    // instead. This will help sibling joining logic when
                    // adjacent content is actually located in parent's
                    // sibling node.
                    parent_of_top_candidate = self.doc.parent(tc);
                    while !is_body(self.doc, parent_of_top_candidate)
                        && self
                            .doc
                            .element_children_count(parent_of_top_candidate.expect("not the top"))
                            == 1
                    {
                        tc = parent_of_top_candidate.expect("not the top");
                        parent_of_top_candidate = self.doc.parent(tc);
                    }
                    if !self.scores.contains_key(&tc) {
                        self.initialize_node(tc);
                    }
                    tc
                }
                _ => {
                    // Move all of the page's children into topCandidate
                    let tc = self.doc.create_element("div");
                    needed_to_create_top_candidate = true;
                    // Move everything (not just elements, also text nodes
                    // etc.) into the container so we even include text
                    // directly in the body:
                    while let Some(c) = self.doc.first_child(page) {
                        self.doc.append_child(tc, c);
                    }

                    self.doc.append_child(page, tc);

                    self.initialize_node(tc);
                    tc
                }
            };
            top_candidate = Some(top);
            let top_candidate = top_candidate.expect("set");

            // Now that we have the top candidate, look through its siblings
            // for content that might also be related. Things like
            // preambles, content split by ads that we removed, etc.
            let mut article_content = self.doc.create_element("div");
            if is_paging {
                self.doc
                    .set_attr(article_content, "id", "readability-content");
            }

            let sibling_score_threshold = (self.score(top_candidate) * 0.2).max(10.0);
            // Keep potential top candidate's parent node to try to get text
            // direction of it later.
            let parent_of_top = self
                .doc
                .parent(top_candidate)
                .expect("the top candidate is in the tree");
            let mut siblings = self.doc.element_children(parent_of_top);

            let mut s = 0usize;
            let mut sl = siblings.len();
            while s < sl {
                let mut sibling = siblings[s];
                let mut append = false;

                if sibling == top_candidate {
                    append = true;
                } else {
                    let mut content_bonus = 0.0;

                    // Give a bonus if sibling nodes and top candidates have
                    // the example same classname
                    let top_class = self.doc.attr(top_candidate, "class");
                    if self.doc.attr(sibling, "class") == top_class && !top_class.is_empty() {
                        content_bonus += self.score(top_candidate) * 0.2;
                    }

                    if self.scores.contains_key(&sibling)
                        && self.score(sibling) + content_bonus >= sibling_score_threshold
                    {
                        append = true;
                    } else if is(self.doc, sibling, "p") {
                        let link_density = self.get_link_density(sibling)?;
                        let node_content = self.get_inner_text(sibling, true)?;
                        let node_length = utf16_len(&node_content);

                        if (node_length > 80 && link_density < 0.25)
                            || (node_length < 80
                                && node_length > 0
                                && link_density == 0.0
                                && SENTENCE_END.is_match(&node_content))
                        {
                            append = true;
                        }
                    }
                }

                if append {
                    if !self
                        .doc
                        .element_name(sibling)
                        .is_some_and(|n| ALTER_TO_DIV_EXCEPTIONS.contains(&n))
                    {
                        // We have a node that isn't a common block level
                        // element, like a form or td tag. Turn it into a
                        // div so it doesn't get filtered out later by
                        // accident.
                        sibling = self.set_node_tag(sibling, "div");
                    }

                    self.doc.append_child(article_content, sibling);
                    // Fetch children again; the appended sibling has left
                    // the list.
                    siblings = self.doc.element_children(parent_of_top);
                    sl -= 1;
                    continue;
                }
                s += 1;
            }

            // So we have all of the content that we need. Now we clean it up
            // for presentation.
            self.prep_article(article_content)?;

            if needed_to_create_top_candidate {
                // We already created a fake div thing, and there wouldn't
                // have been any siblings left for the previous loop, so
                // there's no point trying to create a new div, and then
                // move all the children over. Just assign IDs and class
                // names here. No need to append because that already
                // happened anyway.
                self.doc.set_attr(top_candidate, "id", "readability-page-1");
                self.doc.set_attr(top_candidate, "class", "page");
            } else {
                let div = self.doc.create_element("div");
                self.doc.set_attr(div, "id", "readability-page-1");
                self.doc.set_attr(div, "class", "page");
                while let Some(c) = self.doc.first_child(article_content) {
                    self.doc.append_child(div, c);
                }
                self.doc.append_child(article_content, div);
            }

            let mut parse_successful = true;

            // Now that we've gone through the full algorithm, check to see
            // if we got any meaningful content. If we didn't, we may need
            // to re-run grabArticle with different flags set. This gives us
            // a higher likelihood of finding the content, and the sieve
            // approach gives us a higher likelihood of finding the -right-
            // content.
            let text_length = utf16_len(&self.get_inner_text(article_content, true)?);
            if text_length < self.char_threshold {
                parse_successful = false;
                self.doc.empty(page);
                let restored = self.doc.deep_clone(page_cache);
                for child in self.doc.children(restored).to_vec() {
                    self.doc.append_child(page, child);
                }

                self.attempts.push((article_content, text_length));

                if self.flag_is_active(FLAG_STRIP_UNLIKELYS) {
                    self.remove_flag(FLAG_STRIP_UNLIKELYS);
                } else if self.flag_is_active(FLAG_WEIGHT_CLASSES) {
                    self.remove_flag(FLAG_WEIGHT_CLASSES);
                } else if self.flag_is_active(FLAG_CLEAN_CONDITIONALLY) {
                    self.remove_flag(FLAG_CLEAN_CONDITIONALLY);
                } else {
                    // No luck after removing flags, just return the longest
                    // text we found during the different loops
                    self.attempts.sort_by_key(|a| std::cmp::Reverse(a.1));

                    // But first check if we actually have something
                    if self.attempts[0].1 == 0 {
                        return Ok(None);
                    }

                    article_content = self.attempts[0].0;
                    parse_successful = true;
                }
            }

            if parse_successful {
                // Find out text direction from ancestors of final top
                // candidate.
                let mut ancestors = vec![parent_of_top, top_candidate];
                ancestors.extend(get_node_ancestors(self.doc, parent_of_top, 0));
                for ancestor in ancestors {
                    if ancestor == Document::ROOT {
                        continue;
                    }
                    if let Some(dir) = attr(self.doc, ancestor, "dir")
                        && !dir.is_empty()
                    {
                        self.article_dir = Some(dir.to_string());
                        break;
                    }
                }
                return Ok(Some(article_content));
            }
        }
    }

    /// Try to extract metadata from JSON-LD object. For now, only
    /// Schema.org objects of type Article or its subtypes are supported.
    fn get_json_ld(&mut self) -> Meta {
        for json_ld_element in by_tag(self.doc, Document::ROOT, &["script"]) {
            if attr(self.doc, json_ld_element, "type") != Some("application/ld+json") {
                continue;
            }
            // malformed or unexpected JSON-LD: skip this script, as
            // upstream does
            if let Ok(Some(found)) = self.json_ld_of(json_ld_element) {
                return found;
            }
        }
        Meta::default()
    }

    /// One JSON-LD script's metadata; `None` to try the next script.
    fn json_ld_of(&mut self, element: NodeId) -> std::result::Result<Option<Meta>, Abandon> {
        // Strip CDATA markers if present
        let text = self.text_content(element)?;
        let content = CDATA.replace_all(&text, "");
        let mut parsed = mini_json::parse(&content).map_err(|_| Abandon)?;

        if let Value::Array(items) = &parsed {
            let mut found = None;
            for it in items {
                if is_article_type(Some(it))? {
                    found = Some(it.clone());
                    break;
                }
            }
            let Some(found) = found else {
                return Ok(None);
            };
            parsed = found;
        }

        let context = prop(Some(&parsed), "@context")?;
        let matches = match context {
            Some(Value::String(c)) => SCHEMA_DOT_ORG.is_match(c),
            Some(Value::Object(_) | Value::Array(_) | Value::Null) => {
                matches!(prop(context, "@vocab")?, Some(Value::String(v)) if SCHEMA_DOT_ORG.is_match(v))
            }
            _ => false,
        };
        if !matches {
            return Ok(None);
        }

        let mut parsed = Some(parsed);
        if !js_truthy(prop(parsed.as_ref(), "@type")?)
            && let Some(Value::Array(graph)) = prop(parsed.as_ref(), "@graph")?
        {
            let mut found = None;
            for it in graph {
                let t = prop(Some(it), "@type")?;
                let empty = Value::String(String::new());
                if js_match(Some(if js_truthy(t) {
                    t.expect("truthy")
                } else {
                    &empty
                }))? {
                    found = Some(it.clone());
                    break;
                }
            }
            parsed = found;
        }

        let Some(parsed) = parsed else {
            return Ok(None);
        };
        if !js_truthy(prop(Some(&parsed), "@type")?) || !js_match(prop(Some(&parsed), "@type")?)? {
            return Ok(None);
        }

        let mut md = Meta::default();
        let p = Some(&parsed);

        let name = prop(p, "name")?;
        let headline = prop(p, "headline")?;
        match (name, headline) {
            (Some(Value::String(name)), Some(Value::String(headline))) if name != headline => {
                // we have both name and headline element in the JSON-LD.
                // They should both be the same but some websites like
                // aktualne.cz put their own name into "name" and the
                // article title to "headline" which confuses Readability.
                // So we try to check if either "name" or "headline" closely
                // matches the html title, and if so, use that one. If not,
                // then we use "name" by default.
                let title = self.get_article_title()?;
                let name_matches = text_similarity(name, &title) > 0.75;
                let headline_matches = text_similarity(headline, &title) > 0.75;

                md.title = Some(if headline_matches && !name_matches {
                    headline.clone()
                } else {
                    name.clone()
                });
            }
            (Some(Value::String(name)), _) => md.title = Some(trim(name).to_string()),
            (_, Some(Value::String(headline))) => md.title = Some(trim(headline).to_string()),
            _ => {}
        }
        let author = prop(p, "author")?;
        if js_truthy(author) {
            if let Some(Value::String(n)) = prop(author, "name")? {
                md.byline = Some(trim(n).to_string());
            } else if let Some(Value::Array(authors)) = author
                && let Some(first) = authors.first()
                && js_truthy(Some(first))
                && matches!(prop(Some(first), "name")?, Some(Value::String(_)))
            {
                let mut names = Vec::new();
                for a in authors {
                    if js_truthy(Some(a))
                        && let Some(Value::String(n)) = prop(Some(a), "name")?
                    {
                        names.push(trim(n).to_string());
                    }
                }
                md.byline = Some(names.join(", "));
            }
        }
        if let Some(Value::String(d)) = prop(p, "description")? {
            md.excerpt = Some(trim(d).to_string());
        }
        let publisher = prop(p, "publisher")?;
        if js_truthy(publisher)
            && let Some(Value::String(n)) = prop(publisher, "name")?
        {
            md.site_name = Some(trim(n).to_string());
        }
        if let Some(Value::String(d)) = prop(p, "datePublished")? {
            md.published_time = Some(trim(d).to_string());
        }
        Ok(Some(md))
    }

    /// Attempts to get excerpt and byline metadata for the article.
    fn get_article_metadata(&mut self, jsonld: &Meta) -> Result<Meta> {
        let mut values: HashMap<String, String> = HashMap::new();

        // Find description tags.
        for element in by_tag(self.doc, Document::ROOT, &["meta"]) {
            let element_name = attr(self.doc, element, "name");
            let element_property = attr(self.doc, element, "property");
            let Some(content) = attr(self.doc, element, "content").filter(|c| !c.is_empty()) else {
                continue;
            };
            let mut matched = false;

            // property is a space-separated list of values
            if let Some(property) = element_property.filter(|p| !p.is_empty())
                && let Some(m) = META_PROPERTY.find(property)
            {
                matched = true;
                // Convert to lowercase, and remove any whitespace so we can
                // match below.
                let name = js_compat::remove_whitespace(&lower(m.as_str()));
                values.insert(name, trim(content).to_string());
            }
            // name is a single value
            if !matched
                && let Some(name) = element_name.filter(|n| !n.is_empty())
                && META_NAME.is_match(name)
            {
                // Convert to lowercase, remove any whitespace, and convert
                // dots to colons so we can match below.
                let name = js_compat::remove_whitespace(&lower(name)).replace('.', ":");
                values.insert(name, trim(content).to_string());
            }
        }

        let v = |k: &str| values.get(k).map(String::as_str);
        let mut md = Meta {
            // get title
            title: or(&[
                jsonld.title.as_deref(),
                v("dc:title"),
                v("dcterm:title"),
                v("og:title"),
                v("weibo:article:title"),
                v("weibo:webpage:title"),
                v("title"),
                v("twitter:title"),
                v("parsely-title"),
            ]),
            ..Meta::default()
        };

        if !truthy(md.title.as_deref()) {
            md.title = Some(self.get_article_title()?);
        }

        let v = |k: &str| values.get(k).map(String::as_str);
        let article_author = v("article:author").filter(|a| !js_compat::is_absolute_url(a));

        // get author
        md.byline = or(&[
            jsonld.byline.as_deref(),
            v("dc:creator"),
            v("dcterm:creator"),
            v("author"),
            v("parsely-author"),
            article_author,
        ]);

        // get description
        md.excerpt = or(&[
            jsonld.excerpt.as_deref(),
            v("dc:description"),
            v("dcterm:description"),
            v("og:description"),
            v("weibo:article:description"),
            v("weibo:webpage:description"),
            v("description"),
            v("twitter:description"),
        ]);

        // get site name
        md.site_name = or(&[jsonld.site_name.as_deref(), v("og:site_name")]);

        // get article published time
        md.published_time = or(&[
            jsonld.published_time.as_deref(),
            v("article:published_time"),
            v("parsely-pub-date"),
        ]);

        // in many sites the meta value is escaped with HTML entities, so
        // here we need to unescape it
        for s in [
            &mut md.title,
            &mut md.byline,
            &mut md.excerpt,
            &mut md.site_name,
            &mut md.published_time,
        ]
        .into_iter()
        .flatten()
        {
            *s = unescape_html_entities(s);
        }

        Ok(md)
    }

    /// Check if node is image, or if node contains exactly only one image
    /// whether as a direct child or as its descendants.
    fn is_single_image(&mut self, node: NodeId) -> Result<bool> {
        let mut node = node;
        loop {
            if is(self.doc, node, "img") {
                return Ok(true);
            }
            if self.doc.element_children_count(node) != 1
                || !trim(&self.text_content(node)?).is_empty()
            {
                return Ok(false);
            }
            node = self.doc.element_child(node, 0).expect("a single child");
        }
    }

    /// Find all `<noscript>` that are located after `<img>` nodes, and
    /// which contain only one `<img>` element. Replace the first image with
    /// the image from inside the `<noscript>` tag, and remove the
    /// `<noscript>` tag. This improves the quality of the images we use on
    /// some sites (e.g. Medium).
    fn unwrap_noscript_images(&mut self) -> Result<()> {
        // Find img without source or attributes that might contains image,
        // and remove it. This is done to prevent a placeholder img is
        // replaced by img from noscript in next step.
        for img in by_tag(self.doc, Document::ROOT, &["img"]) {
            let keep = self.doc.element_attrs(img).iter().any(|(k, v)| {
                matches!(k.as_str(), "src" | "srcset" | "data-src" | "data-srcset")
                    || IMAGE_EXT.is_match(v)
            });
            if !keep {
                self.doc.remove(img);
            }
        }

        // Next find noscript and try to extract its image
        for noscript in by_tag(self.doc, Document::ROOT, &["noscript"]) {
            // Parse content of noscript and make sure it only contains
            // image
            if !self.is_single_image(noscript)? {
                continue;
            }
            let tmp = self.doc.create_element("div");
            for c in self.doc.children(noscript).to_vec() {
                let copy = self.doc.deep_clone(c);
                self.doc.append_child(tmp, copy);
            }

            // If noscript has previous sibling and it only contains image,
            // replace it with noscript content. However we also keep old
            // attributes that might contains image.
            let Some(prev_element) = self.doc.previous_element_sibling(noscript) else {
                continue;
            };
            if !self.is_single_image(prev_element)? {
                continue;
            }
            let prev_img = if is(self.doc, prev_element, "img") {
                prev_element
            } else {
                first_by_tag(self.doc, prev_element, "img").expect("a single image")
            };

            let new_img = first_by_tag(self.doc, tmp, "img").expect("a single image");
            for (key, value) in self.doc.element_attrs(prev_img).to_vec() {
                if value.is_empty() {
                    continue;
                }

                if key == "src" || key == "srcset" || IMAGE_EXT.is_match(&value) {
                    if attr(self.doc, new_img, &key) == Some(value.as_str()) {
                        continue;
                    }

                    let attr_name = if self.doc.has_attr(new_img, &key) {
                        format!("data-old-{key}")
                    } else {
                        key
                    };

                    self.doc.set_attr(new_img, &attr_name, &value);
                }
            }

            let replacement = self.doc.first_element_child(tmp).expect("a single image");
            self.doc.replace_with(prev_element, replacement);
        }
        Ok(())
    }

    /// Removes script tags from the document.
    fn remove_scripts(&mut self) -> Result<()> {
        let scripts = by_tag(self.doc, Document::ROOT, &["script", "noscript"]);
        self.remove_nodes(&scripts, None)
    }

    /// Check if this node has only whitespace and a single element with
    /// given tag. Returns false if the DIV node contains non-empty text
    /// nodes or if it contains no element with given tag or more than 1
    /// element.
    fn has_single_tag_inside_element(&mut self, element: NodeId, tag: &str) -> Result<bool> {
        // There should be exactly 1 element child with given tag
        if self.doc.element_children_count(element) != 1
            || !self
                .doc
                .element_child(element, 0)
                .is_some_and(|c| is(self.doc, c, tag))
        {
            return Ok(false);
        }

        // And there should be no text nodes with real content
        for node in self.doc.children(element).to_vec() {
            if is_text(self.doc, node) && HAS_CONTENT.is_match(&self.text_content(node)?) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn is_element_without_content(&mut self, node: NodeId) -> Result<bool> {
        let empty = trim(&self.text_content(node)?).is_empty();
        let children = self.doc.element_children_count(node);
        Ok(empty
            && (children == 0
                || children
                    == by_tag(self.doc, node, &["br"]).len()
                        + by_tag(self.doc, node, &["hr"]).len()))
    }

    /// Wraps each run of phrasing children of `div` in a `<p>`, dropping
    /// whitespace at run edges and runs that are only whitespace.
    fn wrap_phrasing_runs(&mut self, div: NodeId) -> Result<()> {
        let old = self.doc.children(div).to_vec();
        if !old.iter().any(|&c| is_phrasing_content(self.doc, c)) {
            return Ok(());
        }
        self.doc.empty(div);
        let mut out: Vec<NodeId> = Vec::with_capacity(old.len());
        let mut i = 0;
        while i < old.len() {
            if !is_phrasing_content(self.doc, old[i]) {
                out.push(old[i]);
                i += 1;
                continue;
            }
            let mut start = i;
            while i < old.len() && is_phrasing_content(self.doc, old[i]) {
                i += 1;
            }
            let mut end = i;
            while start < end && self.is_whitespace(old[start])? {
                start += 1;
            }
            while end > start && self.is_whitespace(old[end - 1])? {
                end -= 1;
            }
            if start < end {
                let p = self.doc.create_element("p");
                for &c in &old[start..end] {
                    self.doc.append_child(p, c);
                }
                out.push(p);
            }
        }
        for c in out {
            self.doc.append_child(div, c);
        }
        Ok(())
    }

    fn is_whitespace(&mut self, node: NodeId) -> Result<bool> {
        Ok(
            (is_text(self.doc, node) && trim(&self.text_content(node)?).is_empty())
                || is(self.doc, node, "br"),
        )
    }

    /// Get the inner text of a node. This also strips out any excess
    /// whitespace to be found.
    fn get_inner_text(&mut self, e: NodeId, normalize_spaces: bool) -> Result<String> {
        let text = self.text_content(e)?;
        let text = trim(&text);
        if normalize_spaces {
            return Ok(NORMALIZE.replace_all(text, " ").into_owned());
        }
        Ok(text.to_string())
    }

    /// Get the number of times a string s appears in the node e.
    fn get_char_count(&mut self, e: NodeId, s: char) -> Result<usize> {
        Ok(self.get_inner_text(e, true)?.matches(s).count())
    }

    /// Remove the style attribute on every e and under.
    fn clean_styles(&mut self, root: NodeId) {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if !self.doc.is_element(node) {
                continue;
            }
            if self
                .doc
                .element_name(node)
                .is_some_and(|n| lower(n) == "svg")
            {
                continue;
            }
            // Remove `style` and deprecated presentational attributes
            for a in PRESENTATIONAL_ATTRIBUTES {
                self.doc.remove_attr(node, a);
            }
            if self
                .doc
                .element_name(node)
                .is_some_and(|n| DEPRECATED_SIZE_ATTRIBUTE_ELEMS.contains(&n))
            {
                self.doc.remove_attr(node, "width");
                self.doc.remove_attr(node, "height");
            }
            stack.extend(self.doc.children(node).iter().rev());
        }
    }

    /// Get the density of links as a percentage of the content. This is
    /// the amount of text that is inside a link divided by the total text
    /// in the node.
    fn get_link_density(&mut self, element: NodeId) -> Result<f64> {
        let text_length = utf16_len(&self.get_inner_text(element, true)?);
        if text_length == 0 {
            return Ok(0.0);
        }

        let mut link_length = 0.0;
        for link_node in by_tag(self.doc, element, &["a"]) {
            let coefficient = match attr(self.doc, link_node, "href") {
                Some(href) if !href.is_empty() && HASH_URL.is_match(href) => 0.3,
                _ => 1.0,
            };
            link_length += utf16_len(&self.get_inner_text(link_node, true)?) as f64 * coefficient;
        }

        Ok(link_length / text_length as f64)
    }

    /// Get an elements class/id weight. Uses regular expressions to tell if
    /// this element looks good or bad.
    fn get_class_weight(&self, e: NodeId) -> i32 {
        if !self.flag_is_active(FLAG_WEIGHT_CLASSES) {
            return 0;
        }

        let mut weight = 0;

        // Look for a special classname
        let class_name = self.doc.attr(e, "class");
        if !class_name.is_empty() {
            if NEGATIVE.is_match(class_name) {
                weight -= 25;
            }
            if POSITIVE.is_match(class_name) {
                weight += 25;
            }
        }

        // Look for a special ID
        let id = self.doc.attr(e, "id");
        if !id.is_empty() {
            if NEGATIVE.is_match(id) {
                weight -= 25;
            }
            if POSITIVE.is_match(id) {
                weight += 25;
            }
        }

        weight
    }

    /// Clean a node of all elements of type "tag". (Unless it's a
    /// youtube/vimeo video. People love movies.)
    fn clean(&mut self, e: NodeId, tag: &str) -> Result<()> {
        let is_embed = tag == "object" || tag == "embed" || tag == "iframe";

        let nodes = by_tag(self.doc, e, &[tag]);
        self.remove_nodes(
            &nodes,
            Some(&mut |s: &mut Self, element| {
                // Allow youtube and vimeo videos through as people usually
                // want to see those.
                // upstream's object innerHTML check compares tagName to
                // "object" and never fires
                Ok(!(is_embed && any_attribute_matches(s.doc, element, &s.allowed_video_regex)))
            }),
        )
    }

    /// Look for 'data' (as opposed to 'layout') tables, for which we use
    /// similar checks as
    /// https://searchfox.org/mozilla-central/rev/f82d5c549f046cb64ce5602bfd894b7ae807c8f8/accessible/generic/TableAccessible.cpp#19
    fn mark_data_tables(&mut self, root: NodeId) {
        for table in by_tag(self.doc, root, &["table"]) {
            let is_data = self.data_table_of(table);
            self.data_tables.insert(table, is_data);
        }
    }

    fn data_table_of(&self, table: NodeId) -> bool {
        let doc = &*self.doc;
        if attr(doc, table, "role") == Some("presentation") {
            return false;
        }
        if attr(doc, table, "datatable") == Some("0") {
            return false;
        }
        if truthy(attr(doc, table, "summary")) {
            return true;
        }

        if first_by_tag(doc, table, "caption").is_some_and(|c| !doc.children(c).is_empty()) {
            return true;
        }

        // If the table has a descendant with any of these tags, consider a
        // data table:
        if ["col", "colgroup", "tfoot", "thead", "th"]
            .iter()
            .any(|tag| first_by_tag(doc, table, tag).is_some())
        {
            return true;
        }

        // Nested tables indicate a layout table:
        if first_by_tag(doc, table, "table").is_some() {
            return false;
        }

        let (rows, columns) = get_row_and_column_count(doc, table);

        if columns == 1 || rows == 1 {
            // single colum/row tables are commonly used for page layout
            // purposes.
            return false;
        }

        if rows >= 10 || columns > 4 {
            return true;
        }
        // Now just go by size entirely:
        rows.wrapping_mul(columns) > 10
    }

    fn is_data_table(&self, t: NodeId) -> bool {
        self.data_tables.get(&t).copied().unwrap_or(false)
    }

    /// Convert images and figures that have properties like data-src into
    /// images that can be loaded without JS.
    fn fix_lazy_images(&mut self, root: NodeId) {
        for elem in by_tag(self.doc, root, &["img", "picture", "figure"]) {
            // In some sites (e.g. Kotaku), they put 1px square image as
            // base64 data uri in the src attribute. So, here we check if
            // the data uri is too short, just might as well remove it.
            let src = img_property(self.doc, elem, "src").to_string();
            if !src.is_empty()
                && let Some(parts) = B64_DATA_URL.captures(&src)
            {
                // Make sure it's not SVG, because SVG can have a meaningful
                // image in under 133 bytes.
                if &parts[1] == "image/svg+xml" {
                    continue;
                }

                // Make sure this element has other attributes which
                // contains image. If it doesn't, then this src is important
                // and shouldn't be removed.
                let src_could_be_removed = self
                    .doc
                    .element_attrs(elem)
                    .iter()
                    .any(|(k, v)| k != "src" && IMAGE_EXT.is_match(v));

                // Here we assume if image is less than 100 bytes (or 133
                // after encoded to base64) it will be too small, therefore
                // it might be placeholder image.
                if src_could_be_removed {
                    let b64starts = utf16_len(&parts[0]);
                    let b64length = utf16_len(&src) - b64starts;
                    if b64length < 133 {
                        self.doc.remove_attr(elem, "src");
                    }
                }
            }

            let src = img_property(self.doc, elem, "src");
            let srcset = img_property(self.doc, elem, "srcset");
            if (!src.is_empty() || (!srcset.is_empty() && srcset != "null"))
                && !lower(self.doc.attr(elem, "class")).contains("lazy")
            {
                continue;
            }

            for (key, value) in self.doc.element_attrs(elem).to_vec() {
                if key == "src" || key == "srcset" || key == "alt" {
                    continue;
                }
                let copy_to = if SRCSET_LIKE.is_match(&value) {
                    "srcset"
                } else if SRC_LIKE.is_match(&value) {
                    "src"
                } else {
                    continue;
                };
                // if this is an img or picture, set the attribute directly
                if is(self.doc, elem, "img") || is(self.doc, elem, "picture") {
                    self.doc.set_attr(elem, copy_to, &value);
                } else if is(self.doc, elem, "figure")
                    && by_tag(self.doc, elem, &["img", "picture"]).is_empty()
                {
                    // if the item is a <figure> that does not contain an
                    // image or picture, create one and place it inside the
                    // figure; see the nytimes-3 testcase for an example
                    let img = self.doc.create_element("img");
                    self.doc.set_attr(img, copy_to, &value);
                    self.doc.append_child(elem, img);
                }
            }
        }
    }

    fn get_text_density(&mut self, e: NodeId, tags: &[&str]) -> Result<f64> {
        let text_length = utf16_len(&self.get_inner_text(e, true)?);
        if text_length == 0 {
            return Ok(0.0);
        }
        let mut children_length = 0.0;
        for child in by_tag(self.doc, e, tags) {
            children_length += utf16_len(&self.get_inner_text(child, true)?) as f64;
        }
        Ok(children_length / text_length as f64)
    }

    /// Clean an element of all tags of type "tag" if they look fishy.
    /// "Fishy" is an algorithm based on content length, classnames, link
    /// density, number of images & embeds, etc.
    fn clean_conditionally(&mut self, e: NodeId, tag: &str) -> Result<()> {
        if !self.flag_is_active(FLAG_CLEAN_CONDITIONALLY) {
            return Ok(());
        }

        // Gather counts for other typical elements embedded within.
        // Traverse backwards so we can remove nodes at the same time
        // without effecting the traversal.
        let nodes = by_tag(self.doc, e, &[tag]);
        self.remove_nodes(
            &nodes,
            Some(&mut |s: &mut Self, node| s.should_clean_conditionally(node, tag)),
        )
    }

    fn should_clean_conditionally(&mut self, node: NodeId, tag: &str) -> Result<bool> {
        let mut is_list = tag == "ul" || tag == "ol";
        if !is_list {
            let mut list_length = 0.0;
            for list in by_tag(self.doc, node, &["ul", "ol"]) {
                list_length += utf16_len(&self.get_inner_text(list, true)?) as f64;
            }
            is_list = list_length / utf16_len(&self.get_inner_text(node, true)?) as f64 > 0.9;
        }

        // First check if this node IS data table, in which case don't
        // remove it.
        if tag == "table" && self.is_data_table(node) {
            return Ok(false);
        }

        // Next check if we're inside a data table, in which case don't
        // remove it as well.
        if has_ancestor_tag(
            self.doc,
            node,
            "table",
            -1,
            Some(&|t| self.is_data_table(t)),
        ) {
            return Ok(false);
        }

        if has_ancestor_tag(self.doc, node, "code", 0, None) {
            return Ok(false);
        }

        // keep element if it has a data tables
        if by_tag(self.doc, node, &["table"])
            .into_iter()
            .any(|t| self.is_data_table(t))
        {
            return Ok(false);
        }

        let weight = self.get_class_weight(node);

        let content_score = 0;

        if weight + content_score < 0 {
            return Ok(true);
        }

        if self.get_char_count(node, ',')? >= 10 {
            return Ok(false);
        }
        // If there are not very many commas, and the number of
        // non-paragraph elements is more than paragraphs or other ominous
        // signs, remove the element.
        let p = by_tag(self.doc, node, &["p"]).len() as i64;
        let img = by_tag(self.doc, node, &["img"]).len() as i64;
        let li = by_tag(self.doc, node, &["li"]).len() as i64 - 100;
        let input = by_tag(self.doc, node, &["input"]).len() as i64;
        let heading_density = self.get_text_density(node, &["h1", "h2", "h3", "h4", "h5", "h6"])?;

        let mut embed_count = 0;
        for embed in by_tag(self.doc, node, &["object", "embed", "iframe"]) {
            // If this embed has attribute that matches video regex, don't
            // delete it.
            if any_attribute_matches(self.doc, embed, &self.allowed_video_regex) {
                return Ok(false);
            }
            // upstream's object innerHTML check compares tagName to
            // "object" and never fires
            embed_count += 1;
        }

        let inner_text = self.get_inner_text(node, true)?;

        // toss any node whose inner text contains nothing but suspicious
        // words
        if AD_WORDS.is_match(&inner_text) || LOADING_WORDS.is_match(&inner_text) {
            return Ok(true);
        }

        let content_length = utf16_len(&inner_text);
        let link_density = self.get_link_density(node)?;
        let text_density = self.get_text_density(node, TEXTISH_TAGS)?;
        let is_figure_child = has_ancestor_tag(self.doc, node, "figure", 0, None);

        // apply shadiness checks, then check for exceptions
        let mut have_to_remove = false;
        if !is_figure_child && img > 1 && (p as f64 / img as f64) < 0.5 {
            have_to_remove = true; // Bad p to img ratio
        }
        if !is_list && li > p {
            have_to_remove = true; // Too many li's outside of a list
        }
        if input as f64 > (p as f64 / 3.0).floor() {
            have_to_remove = true; // Too many inputs per p
        }
        if !is_list
            && !is_figure_child
            && heading_density < 0.9
            && content_length < 25
            && (img == 0 || img > 2)
            && link_density > 0.0
        {
            have_to_remove = true; // Suspiciously short
        }
        if !is_list && weight < 25 && link_density > 0.2 + self.link_density_modifier {
            have_to_remove = true; // Low weight and a little linky
        }
        if weight >= 25 && link_density > 0.5 + self.link_density_modifier {
            have_to_remove = true; // High weight and mostly links
        }
        if (embed_count == 1 && content_length < 75) || embed_count > 1 {
            have_to_remove = true; // Suspicious embed
        }
        if img == 0 && text_density == 0.0 {
            have_to_remove = true; // No useful content
        }

        // Allow simple lists of images to remain in pages
        if is_list && have_to_remove {
            for child in self.doc.element_children(node) {
                // Don't filter in lists with li's that contain more than
                // one child
                if self.doc.element_children_count(child) > 1 {
                    return Ok(true);
                }
            }
            let li_count = by_tag(self.doc, node, &["li"]).len() as i64;
            // Only allow the list to remain if every li contains an image
            if img == li_count {
                return Ok(false);
            }
        }
        Ok(have_to_remove)
    }

    /// Clean out elements that match the specified conditions.
    fn clean_matched_nodes(
        &mut self,
        e: NodeId,
        filter: &mut dyn FnMut(&mut Self, NodeId, &str) -> Result<bool>,
    ) -> Result<()> {
        let end_of_search_marker_node = get_next_node(self.doc, e, true);
        let mut next = get_next_node(self.doc, e, false);
        while let Some(n) = next
            && next != end_of_search_marker_node
        {
            let match_string = match_string(self.doc, n);
            if filter(self, n, &match_string)? {
                next = self.remove_and_get_next(n);
            } else {
                next = get_next_node(self.doc, n, false);
            }
        }
        Ok(())
    }

    /// Clean out spurious headers from an Element.
    fn clean_headers(&mut self, e: NodeId) -> Result<()> {
        let headers = by_tag(self.doc, e, &["h1", "h2"]);
        self.remove_nodes(
            &headers,
            Some(&mut |s: &mut Self, node| Ok(s.get_class_weight(node) < 0)),
        )
    }

    /// Check if this node is an H1 or H2 element whose content is mostly
    /// the same as the article title.
    fn header_duplicates_title(&mut self, node: NodeId) -> Result<bool> {
        if !is(self.doc, node, "h1") && !is(self.doc, node, "h2") {
            return Ok(false);
        }
        let heading = self.get_inner_text(node, false)?;
        let title = self.article_title.clone().unwrap_or_default();
        Ok(text_similarity(&title, &heading) > 0.75)
    }

    fn flag_is_active(&self, flag: u32) -> bool {
        self.flags & flag > 0
    }

    fn remove_flag(&mut self, flag: u32) {
        self.flags &= !flag;
    }

    /// Runs readability.
    ///
    /// Workflow: 1. Prep the document by removing script tags, css, etc.
    /// 2. Build readability's DOM tree. 3. Grab the article content from
    /// the current dom tree. 4. Replace the current DOM tree with the new
    /// one. 5. Read peacefully.
    ///
    /// `Ok(None)` when nothing readable was found; an error when
    /// `max_elems_to_parse` or `max_text_scanned` is exceeded.
    pub fn parse(&mut self) -> Result<Option<Article>> {
        // Avoid parsing too large documents, as per configuration option
        if self.max_elems_to_parse > 0 {
            let num_tags = self.doc.elements_under(Document::ROOT).len();
            if num_tags > self.max_elems_to_parse {
                return Err(ReadabilityLimitError(format!(
                    "Aborting parsing document; {num_tags} elements found"
                )));
            }
        }

        // Unwrap image from noscript
        self.unwrap_noscript_images()?;

        // Extract JSON-LD metadata before removing scripts
        let json_ld = if self.disable_json_ld {
            Meta::default()
        } else {
            self.get_json_ld()
        };

        // Remove script tags from the document.
        self.remove_scripts()?;

        self.prep_document()?;

        let mut md = self.get_article_metadata(&json_ld)?;
        self.metadata = md.clone();
        self.article_title = md.title.clone();

        let Some(article_content) = self.grab_article()? else {
            return Ok(None);
        };

        self.post_process_content(article_content)?;

        // If we haven't found an excerpt in the article's metadata, use the
        // article's first paragraph as the excerpt. This is used for
        // displaying a preview of the article's content.
        if !truthy(md.excerpt.as_deref())
            && let Some(first) = first_by_tag(self.doc, article_content, "p")
        {
            md.excerpt = Some(trim(&self.text_content(first)?).to_string());
        }

        // the content gets an owner document of its own, as Java's holder
        let mut holder = Document::new(self.base_uri.as_deref().unwrap_or(""));
        let content = holder.import(self.doc, article_content);
        holder.append_child(Document::ROOT, content);

        let byline = or(&[md.byline.as_deref(), self.article_byline.as_deref()]);
        let text_content = self.text_content(article_content)?;
        Ok(Some(Article {
            title: self.article_title.clone(),
            byline,
            dir: self.article_dir.clone(),
            lang: self.article_lang.clone(),
            document: holder,
            content,
            text_content,
            excerpt: md.excerpt,
            site_name: md.site_name,
            published_time: md.published_time,
        }))
    }
}

/// DOM `document.baseURI`: the first `<base href>`, resolved against the
/// document URI.
fn compute_base_uri(doc: &Document, document_uri: Option<&str>) -> Option<String> {
    for base in by_tag(doc, Document::ROOT, &["base"]) {
        if let Some(href) = attr(doc, base, "href") {
            return js_compat::resolve_url(document_uri, href)
                .or_else(|| document_uri.map(str::to_string));
        }
    }
    document_uri.map(str::to_string)
}

fn word_count(s: &str) -> usize {
    split_length(s, &WS_RUN)
}

/// Traverse the DOM from node to node, starting at the node passed in.
/// Pass true for the second parameter to indicate this node itself (and
/// its kids) are going away, and we want the next node over. Calling this
/// in a loop will traverse the DOM depth-first.
fn get_next_node(doc: &Document, node: NodeId, ignore_self_and_kids: bool) -> Option<NodeId> {
    // First check for kids if those aren't being ignored
    if !ignore_self_and_kids && let Some(c) = doc.first_element_child(node) {
        return Some(c);
    }
    // Then for siblings...
    if let Some(s) = doc.next_element_sibling(node) {
        return Some(s);
    }
    // And finally, move up the parent chain *and* find a sibling (because
    // this is depth-first traversal, we will have already seen the parent
    // nodes themselves).
    let mut node = Some(node);
    loop {
        node = node.and_then(|n| doc.parent(n));
        match node {
            Some(n) if doc.next_element_sibling(n).is_none() => continue,
            _ => break,
        }
    }
    node.and_then(|n| doc.next_element_sibling(n))
}

/// Compares second text to first one: 1 = same text, 0 = completely
/// different text. Splits both texts into words and finds words that are
/// unique in the second text.
fn text_similarity(text_a: &str, text_b: &str) -> f64 {
    let tokens_a = tokens(text_a);
    let tokens_b = tokens(text_b);
    if tokens_a.is_empty() || tokens_b.is_empty() {
        return 0.0;
    }
    let uniq_tokens_b: Vec<&str> = tokens_b
        .iter()
        .filter(|t| !tokens_a.contains(t))
        .map(String::as_str)
        .collect();
    let distance_b =
        utf16_len(&uniq_tokens_b.join(" ")) as f64 / utf16_len(&tokens_b.join(" ")) as f64;
    1.0 - distance_b
}

fn tokens(text: &str) -> Vec<String> {
    TOKENIZE
        .split(&lower(text))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// Ancestors nearest first; like the DOM, the document node is the last
/// one.
fn get_node_ancestors(doc: &Document, node: NodeId, max_depth: usize) -> Vec<NodeId> {
    let mut i = 0;
    let mut ancestors = Vec::new();
    let mut node = node;
    while let Some(parent) = doc.parent(node) {
        ancestors.push(parent);
        i += 1;
        if max_depth > 0 && i == max_depth {
            break;
        }
        node = parent;
    }
    ancestors
}

fn match_string(doc: &Document, node: NodeId) -> String {
    format!("{} {}", doc.attr(node, "class"), doc.attr(node, "id"))
}

fn is_body(doc: &Document, e: Option<NodeId>) -> bool {
    e.is_none_or(|e| is(doc, e, "body"))
}

/// The first truthy value (Java's `or`).
fn or(values: &[Option<&str>]) -> Option<String> {
    values
        .iter()
        .find(|v| truthy(**v))
        .map(|v| v.expect("truthy").to_string())
}

/// Converts some of the common HTML entities in string to their
/// corresponding characters.
pub(crate) fn unescape_html_entities(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let named = ESCAPED_ENTITY.replace_all(s, |m: &regex::Captures| {
        match &m[1] {
            "lt" => "<",
            "gt" => ">",
            "amp" => "&",
            "quot" => "\"",
            _ => "'",
        }
        .to_string()
    });
    NUMERIC_ENTITY
        .replace_all(&named, |m: &regex::Captures| {
            let num = match m.get(1) {
                Some(hex) => u64::from_str_radix(hex.as_str(), 16),
                None => m[2].parse::<u64>(),
            }
            .ok()
            // Java: Long.parseLong; beyond i64::MAX it is Long.MAX_VALUE
            .filter(|&n| n <= i64::MAX as u64)
            .unwrap_or(i64::MAX as u64);
            // these character references are replaced by a conforming HTML
            // parser
            let c = u32::try_from(num)
                .ok()
                .filter(|&n| n != 0)
                .and_then(char::from_u32)
                .unwrap_or('\u{FFFD}');
            c.to_string()
        })
        .into_owned()
}

/// JS `obj[key]`: `None` for undefined; a TypeError on a null or
/// undefined receiver.
fn prop<'v>(obj: Option<&'v Value>, key: &str) -> std::result::Result<Option<&'v Value>, Abandon> {
    match obj {
        None | Some(Value::Null) => Err(Abandon),
        Some(v) => Ok(v.get(key)),
    }
}

fn js_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(d)) => truthy_number(*d),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// JS `value.match(JSON_LD_ARTICLE_TYPES)`; a non-string receiver has no
/// `match()` and throws.
fn js_match(value: Option<&Value>) -> std::result::Result<bool, Abandon> {
    match value {
        Some(Value::String(s)) => Ok(JSON_LD_ARTICLE_TYPES.is_match(s)),
        _ => Err(Abandon),
    }
}

fn is_article_type(it: Option<&Value>) -> std::result::Result<bool, Abandon> {
    let t = prop(it, "@type")?;
    Ok(js_truthy(t) && js_match(t)?)
}

/// Determine whether element has any children block level elements.
fn has_child_block_element(doc: &Document, element: NodeId) -> bool {
    doc.elements_under(element).into_iter().any(|e| {
        e != element
            && doc
                .element_name(e)
                .is_some_and(|n| DIV_TO_P_ELEMS.contains(&n))
    })
}

/// Determine if a node qualifies as phrasing content.
/// https://developer.mozilla.org/en-US/docs/Web/Guide/HTML/Content_categories#Phrasing_content
fn is_phrasing_content(doc: &Document, node: NodeId) -> bool {
    if is_text(doc, node) {
        return true;
    }
    let Some(tag) = doc.element_name(node) else {
        return false;
    };
    if PHRASING_ELEMS.contains(&tag) {
        return true;
    }
    if matches!(tag, "a" | "del" | "ins") {
        return doc
            .children(node)
            .iter()
            .all(|&c| is_phrasing_content(doc, c));
    }
    false
}

fn any_attribute_matches(doc: &Document, element: NodeId, p: &Regex) -> bool {
    doc.element_attrs(element)
        .iter()
        .any(|(_, v)| p.is_match(v))
}

/// Check if a given node has one of its ancestor tag name matching the
/// provided one. `max_depth` 0 is upstream's default of 3; negative is no
/// limit.
fn has_ancestor_tag(
    doc: &Document,
    node: NodeId,
    tag_name: &str,
    max_depth: i32,
    filter_fn: Option<&dyn Fn(NodeId) -> bool>,
) -> bool {
    let max_depth = if max_depth == 0 { 3 } else { max_depth };
    let mut depth = 0;
    let mut node = node;
    while let Some(parent) = doc.parent(node) {
        if max_depth > 0 && depth > max_depth {
            return false;
        }
        if is(doc, parent, tag_name) && filter_fn.is_none_or(|f| f(parent)) {
            return true;
        }
        node = parent;
        depth += 1;
    }
    false
}

/// How many rows and columns this table has.
fn get_row_and_column_count(doc: &Document, table: NodeId) -> (i32, i32) {
    let mut rows = 0.0;
    let mut columns: f64 = 0.0;
    for tr in by_tag(doc, table, &["tr"]) {
        let rowspan = row_or_col_span(attr(doc, tr, "rowspan"));
        rows += if truthy_number(rowspan) { rowspan } else { 1.0 };

        // Now look for column-related info
        let mut columns_in_this_row = 0.0;
        for cell in by_tag(doc, tr, &["td"]) {
            let colspan = row_or_col_span(attr(doc, cell, "colspan"));
            columns_in_this_row += if truthy_number(colspan) { colspan } else { 1.0 };
        }
        columns = columns.max(columns_in_this_row);
    }
    // Java's (int) cast: truncation, saturating
    (rows as i32, columns as i32)
}

fn row_or_col_span(value: Option<&str>) -> f64 {
    match value {
        Some(v) if !v.is_empty() => parse_int(v),
        _ => 0.0,
    }
}

/// DOM `img.src`/`img.srcset`; other elements have no such property.
fn img_property<'d>(doc: &'d Document, elem: NodeId, name: &str) -> &'d str {
    if is(doc, elem, "img") {
        doc.attr(elem, name)
    } else {
        ""
    }
}

fn is_probably_visible(doc: &Document, node: NodeId) -> bool {
    crate::dom::style(doc, node, "display") != "none"
        && crate::dom::style(doc, node, "visibility") != "hidden"
        && !doc.has_attr(node, "hidden")
        // check for "fallback-image" so that wikimedia math images are
        // displayed
        && (!doc.has_attr(node, "aria-hidden")
            || doc.attr(node, "aria-hidden") != "true"
            || doc.attr(node, "class").contains("fallback-image"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regexes_compile() {
        for r in [
            &UNLIKELY_CANDIDATES,
            &OK_MAYBE_ITS_A_CANDIDATE,
            &POSITIVE,
            &NEGATIVE,
            &BYLINE,
            &NORMALIZE,
            &VIDEOS,
            &SHARE_ELEMENTS,
            &TOKENIZE,
            &WHITESPACE,
            &HAS_CONTENT,
            &HASH_URL,
            &SRCSET_URL,
            &B64_DATA_URL,
            &COMMAS,
            &JSON_LD_ARTICLE_TYPES,
            &AD_WORDS,
            &LOADING_WORDS,
            &IMAGE_EXT,
            &SRCSET_LIKE,
            &SRC_LIKE,
            &SENTENCE_END,
            &CDATA,
            &SCHEMA_DOT_ORG,
            &ESCAPED_ENTITY,
            &NUMERIC_ENTITY,
            &META_PROPERTY,
            &META_NAME,
            &TITLE_SEPARATOR,
            &TITLE_HIERARCHICAL_SEPARATOR,
            &TITLE_FIRST_PART,
            &ASCII_WS_RUN,
        ] {
            LazyLock::force(r);
        }
    }

    #[test]
    fn java_end_and_ascii_case() {
        assert!(NEGATIVE.is_match("x hid\n"));
        assert!(NEGATIVE.is_match("HIDDEN"));
        // ASCII-only case folding: the Kelvin sign is not a K
        assert!(!BYLINE.is_match("\u{212A}"));
        assert!(VIDEOS.is_match("//live\u{e9}bilibili.com"));
        for t in ["BlogPosting", "ReportageNewsArticle", "Article"] {
            assert!(JSON_LD_ARTICLE_TYPES.is_match(t), "{t}");
        }
        assert!(!JSON_LD_ARTICLE_TYPES.is_match("Organization"));
    }

    #[test]
    fn unescapes_entities() {
        assert_eq!(
            "a<b & '\u{263A}\u{FFFD}",
            unescape_html_entities("a&lt;b &amp; &apos;&#x263a;&#0;")
        );
    }
}
