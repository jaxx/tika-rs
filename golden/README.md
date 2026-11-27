# Golden outputs

Reference outputs from **Java Tika built from the local checkout**
(commit in `TIKA_COMMIT`). Parity tests compare tika-rs against them through
the `tika-golden` crate. Generated, never hand-edited.

| File | Contents |
|------|----------|
| `corpora.tsv` | corpus id → `test-documents` dir inside the Java checkout |
| `<corpus>/detect.tsv` | per file: `mimetypes` (MimeTypes, bytes only), `mimetypes+name` (MimeTypes, bytes + file name), `default` (DefaultDetector incl. container detectors) |
| `<corpus>/rmeta/<file>.json` | `tika-app -J -x` equivalent: metadata list, XHTML in `tk:content`. Only for corpora a parser phase needs |

Input documents are not copied; tests read them from the Java checkout
(`$TIKA_SRC`, default `C:\projects\claude\tika`) and skip when it is absent.

## Regenerate

Needs Docker (engine in WSL; see `DOCKER_MOUNT_PREFIX` in the scripts).

```
tools/golden/build-tika.sh                 # ~5 min first time; jar -> tools/golden/dist/
tools/golden/gen.sh detect                 # all corpora, ~2 min
tools/golden/gen.sh rmeta <corpus>...      # e.g. tika-parser-text-module
tools/golden/gen.sh list                   # corpus ids
```

After pulling a new Java commit, rebuild and regenerate everything, then
review the golden diff: a changed golden is a Java behaviour change to port.

## What parity ignores

`tika_golden::Corpus::rmeta` drops or normalises values a Rust port cannot
reproduce:

- `VOLATILE_KEYS` (timings) and `JAVA_ONLY_KEYS` (values naming Java
  classes, e.g. `tk:parsed-by`) are removed.
- `tk:exception:*` values are Java stack traces; only the first line
  (`<class name>: <message>`, `TikaError::java_to_string()`) is compared.
