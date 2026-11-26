---
name: port-parser
description: >
  Extra steps for porting a Tika parser module (tika-parser-*-module) to a
  tika-rs parser crate: choosing a Rust format crate, fixtures, XHTML output
  parity, registration. Use when porting a parser or adding a file format.
---

# Port a Tika parser

Runs inside the [`port-java`](../port-java/SKILL.md) recipe; these steps
extend its steps 2–6. Java modules live under
`tika-parsers/tika-parsers-standard/tika-parsers-standard-modules/`.

## Steps

1. **Choose the format engine.** Java parsers usually wrap a library (POI,
   PDFBox, commons-compress). Port Tika's glue; pick a Rust crate for the
   engine. Prefer: pure Rust, maintained in the last year, permissive
   license (MIT/Apache/BSD), no `unsafe`-heavy C bindings. Record the choice
   and the rejected alternatives as one line in the crate's `README.md`.
   Done when the crate parses the module's fixtures in a scratch test.

2. **Crate.** `crates/tika-parser-<family>/`, depends on `tika-core` only
   (plus engine crates). One Rust module per Java parser class.

3. **Fixtures.** Copy only the test documents the ported tests use from the
   module's `src/test/resources/test-documents/` into
   `crates/tika-parser-<family>/tests/fixtures/`.

4. **Output parity.** The XHTML event stream is the contract: same element
   names, nesting, attributes (`class`, `id`), and the same metadata keys and
   values as Java. Port Java's `assertContains`/`getXML` assertions verbatim.
   Then generate rmeta goldens for the module
   (`tools/golden/gen.sh rmeta <module-dir-name>`) and add a parity test over
   every document in that corpus.

5. **Register.** Add the parser to `tika-parsers-standard` behind a cargo
   feature named after the family, enabled by default.

6. **Status.** Add the module's parser classes to `porting-status.md`,
   including any formats the engine cannot handle (as deviations).
