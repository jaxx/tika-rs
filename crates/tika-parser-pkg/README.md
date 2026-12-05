# tika-parser-pkg

Port of Tika's `tika-parser-pkg-module`, as far as it goes:

- `CompressorParser`: a compressed document (gzip, bzip2, xz, lzma, Z,
  zlib, brotli, framed snappy, framed lz4) and its one embedded document,
  named from the gzip header or the container's name.
- `PackageParser`: the entries of a tar, ar or cpio archive.
- `GZipSpecializationDetector`: gzip holding a WARC, an ARC or a Blender
  file.

Engine: the Commons Compress port in `tika-commons-compress` (the
compressors over bzip2/libbz2-rs-sys, lzma-rust2, brotli-decompressor,
snap, lz4_flex and flate2; tar, ar and cpio ported). Rejected: the `tar`
crate (no PAX/GNU sparse handling or GNU long names as commons-compress
reads them, other errors), `xz2`/`zstd` (C bindings), `async-compression`
(async, the same engines). The `tar` crate is a dev-dependency only, to
write test archives.

Not ported yet: `ZipParser`, `SevenZParser`, `RarParser`/`UnrarParser`,
the comic book parsers and `ComicBookDetector`; pack200, arj and dump;
zstd is left out as in tika-app (no zstd-jni). See `docs/porting-status.md`.
