# tika-parser-zip-commons

Port of Java Tika's `tika-parser-zip-commons`: `DefaultZipContainerDetector`
(archive and compressor types; for a zip, the package type its
`ZipContainerDetector`s find), `StreamingZipContainerDetector`, the nine
zip container detectors of the module's service file, and
`org.apache.tika.zip.utils` (`ZipEntryPaths`, `ZipFileHelper`,
`ZipSalvager`).

Engine: `tika-commons-compress`, this workspace's port of Commons Compress
(see its README for the choice and the rejected crates).

The zip the detector opens stays the stream's open container as an
`Arc<ZipFile>`, for the parser.
