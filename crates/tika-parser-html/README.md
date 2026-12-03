# tika-parser-html

Port of Java Tika's `tika-parser-html-module`: `JSoupParser` with its
`HtmlHandler`, the `HtmlMapper`s (`DefaultHtmlMapper`,
`IdentityHtmlMapper`), `XHTMLDowngradeHandler` and the `JsoupFilter`s
(`CompositeJsoupFilter`; `ReadabilityJsoupFilter` waits on
`tika-readability`).

Engine: html5ever 0.40 (the WHATWG tokenizer and tree builder) with an
adapter in `src/dom.rs` that reproduces jsoup 1.24.1's tree where it
departs from the spec: self-closing tags, `<?…?>` processing
instructions, `noscript` content in `head`, whitespace around
`html`/`head`/`body`, and CR LF / CR kept in text. Checked with
`tools/html/JsoupEventsProbe.java` (the module's fixtures and 3000
random tag-soup documents: 2888 of 3027 match; the rest are counted in
`tests/java_jsoup_events_parity.rs`). Rejected: porting jsoup (about
25k lines of Java), and a hybrid of html5ever's tokenizer with a ported
jsoup tree builder (most of the port's size for few extra matches).
