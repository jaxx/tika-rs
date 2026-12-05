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
- `compressors::CompressorStreamFactory` and its streams: gzip and Z
  (ported), bzip2, xz, lzma, brotli, framed snappy, framed lz4 and zlib
  (engines: bzip2 over libbz2-rs-sys, lzma-rust2, a port of XZ for Java,
  brotli-decompressor, snap, lz4_flex, flate2), with the memory limit.
- `archivers::ArchiveStreamFactory` and the tar (PAX, GNU long names and
  sparse files), ar and cpio input streams.

Engine: a port, deflate through flate2 (`Decompress` in raw mode, as
`new Inflater(true)`). Rejected: the `zip` crate (decodes names without the
UTF-8 flag as CP437 where commons-compress uses UTF-8 with `?`, opens and
fails differently, has no streaming reader with commons-compress's
data-descriptor rules, rejects duplicate names) and rc-zip (a sans-I/O
reader, none of those rules either). The `zip` crate is a dev-dependency
only, to build test archives.

Not ported yet: the 7z, arj and dump archives; the pack200, snappy-raw,
lz4-block, deflate64 and zstd compressors; and these zip methods:
bzip2, deflate64, implode, unshrink, zstd, xz. Entries using them are listed and pass the
feature checks as in Java, but reading their data is an `Unsupported`
error. Of the extra fields only zip64, Unicode path and Unicode comment are
parsed; the rest keep their bytes.
