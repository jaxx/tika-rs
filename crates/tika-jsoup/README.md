# tika-jsoup

jsoup 1.24.1's HTML document model for tika-rs: `Jsoup.parse`, the tree
(`Document`, `Node`, `NodeKind`), the navigation and mutation API that
`tika-parser-html` and `tika-readability` use, and `outerHtml()`/`html()`
with prettyPrint off. `tika-parser-html` re-exports it as
`tika_parser_html::dom`.

Engine: html5ever 0.40 (the WHATWG tokenizer and tree builder) with an
adapter in `src/lib.rs` that reproduces jsoup's tree where it departs from
the spec: self-closing tags, `<?…?>` processing instructions, `noscript`
content in `head`, whitespace around `html`/`head`/`body`, CR LF / CR kept
in text, and data nodes in raw-text elements. Checked with
`tools/html/JsoupEventsProbe.java` (the html module's fixtures and 3000
random tag-soup documents: 2903 of 3027 match;
`tests/java_jsoup_events_parity.rs`) and `tools/html/JsoupHtmlProbe.java`
(the same documents serialized; `tests/java_jsoup_html_parity.rs`).
Rejected: porting jsoup (about 25k lines of Java), and a hybrid of
html5ever's tokenizer with a ported jsoup tree builder (most of the port's
size for few extra matches).
