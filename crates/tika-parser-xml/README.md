# tika-parser-xml

Port of Java Tika's `tika-parser-xml-module`: `XMLParser` and its
subclasses (`DcXMLParser`, `FictionBookParser`,
`TextAndAttributeXMLParser`), the metadata handlers, `XMLProfiler`,
`TMXParser` and the XLIFF 1.2 parsers (`XLIFF12Parser`, `XLZParser`).

XML engine: tika-core's `java::xml::sax_parser`, a port of the JDK 21
Xerces SAX parser as `XMLReaderUtils` configures it (namespace-aware,
secure processing), checked event by event against the JDK with
`tools/xml/SaxEventsProbe.java`. Rejected: quick-xml and xml-rs, whose
events, entity handling and error messages differ from Xerces' (Tika
reports the messages and stops where Xerces stops).

Zip engine (`XLZParser`): the `zip` crate (pure Rust, MIT; deflate only,
through flate2), in central-directory order as Java's `ZipFile`.
Rejected: rc-zip (sans-I/O state machine, more glue for one loop over
entries) and a hand-written reader.
