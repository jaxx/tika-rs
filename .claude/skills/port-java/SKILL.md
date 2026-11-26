---
name: port-java
description: >
  Recipe for porting a Java class or package from the Apache Tika source tree
  into tika-rs, tests included. Use when asked to port a Tika class, continue
  the port, or take the next porting step.
---

# Port a Java class to tika-rs

Java source: `C:\projects\claude\tika`. Mapping rules:
[`docs/architecture.md`](../../../docs/architecture.md). Queue:
[`docs/porting-status.md`](../../../docs/porting-status.md).

## Steps

1. **Pick the slice.** The user's target, else the **Next** line of
   `porting-status.md`. A slice is one class or a tight cluster that cannot
   compile apart. Done when every Java dependency of the slice is already
   `done` in the status file (if one is not, port it first).

2. **Read the Java.** The class, its JUnit test
   (`src/test/java/...<Name>Test.java`), and any test resources it loads.
   Done when you can list every public member and every test method.

3. **Port the tests first.** Into `crates/<crate>/tests/<package>_<name>.rs`
   (or a `#[cfg(test)]` module for private items). One `#[test]` per Java
   test method, snake_cased Java name, with a `// Java: <Class>#<method>`
   comment. Copy test resources into `crates/<crate>/tests/fixtures/`. The
   build should go *red*.

4. **Port the code.** Follow `architecture.md`. Preserve behaviour exactly —
   ordering, defaults, metadata key strings, edge cases — including quirks;
   comment each quirk with what Java does. Add new mapping rules to
   `architecture.md`, not to the code.

5. **Go green.**
   ```
   cargo fmt --all
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
   Done when all three are clean.

   If the slice produces output covered by [`golden/`](../../../golden/README.md)
   (detection, parsed metadata/XHTML), add or extend a parity test using the
   `tika-golden` crate. Pending mismatches go in an explicit ratchet list in
   the test, each with a reason; a new mismatch is a bug to fix, not to list.

6. **Record it.** In `porting-status.md`: set the row `done`, fill Rust path,
   tests, and every deviation (behaviour you changed or skipped, with
   reason); then rewrite **Next**. Done when every public Java member is
   either ported or listed as a deviation, and every Java test assertion is
   either ported or listed as skipped.

For a parser module, also follow [`port-parser`](../port-parser/SKILL.md).
