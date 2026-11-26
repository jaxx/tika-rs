# tika-rs

Rust port of Apache Tika. Java original (read-only reference):
`C:\projects\claude\tika`.

- **Porting anything** → `port-java` skill; parsers also `port-parser`.
- **Where we are / what's next** → `docs/porting-status.md` ("Next" line).
- **Roadmap** → `docs/PLAN.md`. **Java→Rust rules** → `docs/architecture.md`.
- **Java reference outputs** (detection, `-J` metadata/XHTML) → `golden/README.md`;
  regenerate via Docker with `tools/golden/`.

## Ground rules

- Gate before calling work done: `cargo fmt --all`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`.
- Behaviour matches Java; every deviation is recorded in
  `porting-status.md`.
- Every `.rs` file starts with `// SPDX-License-Identifier: Apache-2.0`.
- Treat `C:\projects\claude\tika` as read-only.
