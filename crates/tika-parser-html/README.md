# tika-parser-html

Port of Java Tika's `tika-parser-html-module`: `JSoupParser` with its
`HtmlHandler`, the `HtmlMapper`s (`DefaultHtmlMapper`,
`IdentityHtmlMapper`), `XHTMLDowngradeHandler` and the `JsoupFilter`s
(`CompositeJsoupFilter`, `ReadabilityJsoupFilter` over
`tika-readability`).

Engine: jsoup's document model is the `tika-jsoup` crate (html5ever 0.40
plus an adapter that reproduces jsoup 1.24.1's tree), re-exported here as
`dom`; see its README for the engine choice and its parity checks.
