# tika-commons-compress

The parts of Apache Commons Compress 1.28.0 that Tika's zip and package
code uses, ported so detection and parsing behave as Java's does:

- `archivers::detect` and `compressors::detect` (`ArchiveStreamFactory.detect`,
  `CompressorStreamFactory.detect`), the tar header parse included for the
  COMPRESS-117 check.
- `archivers::zip`: `ZipFile` (central directory, zip64, Unicode extra
  fields, preamble offset), `ZipArchiveInputStream` (local headers, data
  descriptors, the stored-entry scan, APK signing block),
  `ZipArchiveOutputStream` (what `ZipSalvager` writes with), and
  `UnsupportedZipFeatureException`.

Engine: a port, deflate through flate2 (`Decompress` in raw mode, as
`new Inflater(true)`). Rejected: the `zip` crate (decodes names without the
UTF-8 flag as CP437 where commons-compress uses UTF-8 with `?`, opens and
fails differently, has no streaming reader with commons-compress's
data-descriptor rules, rejects duplicate names) and rc-zip (a sans-I/O
reader, none of those rules either). The `zip` crate is a dev-dependency
only, to build test archives.

Not ported yet: the other archive formats' streams (tar, ar, cpio, 7z, ...),
the compressors' streams, and these zip methods: bzip2, deflate64,
implode, unshrink, zstd, xz. Entries using them are listed and pass the
feature checks as in Java, but reading their data is an `Unsupported`
error. Of the extra fields only zip64, Unicode path and Unicode comment are
parsed; the rest keep their bytes.
