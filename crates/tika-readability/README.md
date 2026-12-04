# tika-readability

Port of Java Tika's `tika-readability`: Tika's Java port of Mozilla's
[Readability.js](https://github.com/mozilla/readability) (Copyright (c)
2010 Arc90 Inc and Copyright (c) 2010-2026 Mozilla and Contributors,
Apache License 2.0), over `tika-jsoup`'s document model. Used by
`tika-parser-html`'s `ReadabilityJsoupFilter` (the CLI's `-T`).

No third-party engine: the algorithm is ported as is, with Java's regex
semantics kept (`regex` crate, ASCII-only case folding where Java has it).

Mozilla's conformance pages are not committed. To run
`tests/upstream_test_pages.rs` against them:

    sh tools/readability/fetch-test-pages.sh

(downloads the pinned upstream commit under `target/`, sha512-checked), or
set `TIKA_READABILITY_TEST_PAGES` to a `test/test-pages` directory.
Without them the test only prints a note.
