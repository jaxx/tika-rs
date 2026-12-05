// SPDX-License-Identifier: Apache-2.0
//
// The SAX events the JDK's parser sends, configured as Tika's
// XMLReaderUtils.getSAXParser() configures it (commons-secure-xml
// SecureSAXParserFactory.newNSInstance(), not validating), with every
// external entity answered by an empty stream as OfflineEntityResolver does.
// Inputs: hand-written edge cases, the xml module's test documents, and
// random documents. Writes crates/tika-core/tests/fixtures/java_sax_events.tsv
// (name, input as hex, events; escaped), which
// crates/tika-core/tests/java_sax_parser_parity.rs replays.
//   docker run --rm -v <tika-rs>:/w -v <tika>:/tika -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/xml/SaxEventsProbe.java
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

import javax.xml.parsers.SAXParser;

import org.xml.sax.Attributes;
import org.xml.sax.InputSource;
import org.xml.sax.SAXException;
import org.xml.sax.helpers.DefaultHandler;

import org.apache.tika.utils.XMLReaderUtils;

public class SaxEventsProbe {
    static String esc(String s) {
        StringBuilder b = new StringBuilder();
        for (char c : s.toCharArray()) {
            switch (c) {
                case '\\' -> b.append("\\\\");
                case '\t' -> b.append("\\t");
                case '\n' -> b.append("\\n");
                case '\r' -> b.append("\\r");
                default -> b.append(c);
            }
        }
        return b.toString();
    }

    static String hex(byte[] bytes) {
        StringBuilder b = new StringBuilder();
        for (byte x : bytes) {
            b.append(String.format("%02x", x & 0xff));
        }
        return b.toString();
    }

    static final String CWD = System.getProperty("user.dir").replace('\\', '/');

    /** One event per line; adjacent characters (and whitespace) joined. */
    static class Recorder extends DefaultHandler {
        final List<String> events = new ArrayList<>();
        final StringBuilder text = new StringBuilder();
        char textKind = 0;

        void flush() {
            if (text.length() > 0) {
                events.add(textKind + " " + text);
                text.setLength(0);
            }
            textKind = 0;
        }

        void text(char kind, char[] ch, int start, int length) {
            if (textKind != kind) {
                flush();
                textKind = kind;
            }
            text.append(ch, start, length);
        }

        void add(String e) {
            flush();
            events.add(e);
        }

        @Override
        public InputSource resolveEntity(String publicId, String systemId) {
            String sys = systemId == null ? null : systemId.replace(CWD, "CWD");
            add("R " + publicId + " " + sys);
            return new InputSource(new ByteArrayInputStream(new byte[0]));
        }

        @Override
        public void startDocument() {
            add("SD");
        }

        @Override
        public void endDocument() {
            add("ED");
        }

        @Override
        public void startPrefixMapping(String prefix, String uri) {
            add("M " + prefix + " " + uri);
        }

        @Override
        public void endPrefixMapping(String prefix) {
            add("N " + prefix);
        }

        @Override
        public void startElement(String uri, String localName, String qName, Attributes atts) {
            add("S {" + uri + "}" + localName + " " + qName);
            for (int i = 0; i < atts.getLength(); i++) {
                add("A {" + atts.getURI(i) + "}" + atts.getLocalName(i) + " " + atts.getQName(i)
                        + " " + atts.getType(i) + "=" + atts.getValue(i));
            }
        }

        @Override
        public void endElement(String uri, String localName, String qName) {
            add("E {" + uri + "}" + localName + " " + qName);
        }

        @Override
        public void characters(char[] ch, int start, int length) {
            text('C', ch, start, length);
        }

        @Override
        public void ignorableWhitespace(char[] ch, int start, int length) {
            text('W', ch, start, length);
        }

        @Override
        public void processingInstruction(String target, String data) {
            add("P " + target + " " + data);
        }

        @Override
        public void skippedEntity(String name) {
            add("K " + name);
        }
    }

    static String run(byte[] input) throws Exception {
        Recorder r = new Recorder();
        SAXParser parser = XMLReaderUtils.getSAXParser();
        try {
            parser.parse(new ByteArrayInputStream(input), r);
        } catch (SAXException e) {
            r.add("X " + e);
        } catch (IOException e) {
            r.add("X " + e);
        }
        r.flush();
        return String.join("\n", r.events);
    }

    static final String[] CASES = {
            "<a/>",
            "<a>text</a>",
            "",
            "   ",
            "text",
            "<a>",
            "<a></b>",
            "<a><b></a>",
            "<a/><b/>",
            "<a/>trailing",
            "<a/><!-- c --><?pi data?>",
            "<?xml version=\"1.0\"?><a/>",
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><a/>",
            "<?xml version=\"2.0\"?><a/>",
            "<?xml version='1.0' encoding='bogus-enc'?><a/>",
            " <?xml version=\"1.0\"?><a/>",
            "<a x=\"1\" y='2'/>",
            "<a x=\"1\" x=\"2\"/>",
            "<a x=1/>",
            "<a x=\"a<b\"/>",
            "<a x=\"a\tb\nc\r\nd\"/>",
            "<a x=\"&#9;&#10;&amp;&lt;\"/>",
            "<a>&lt;&gt;&amp;&apos;&quot;</a>",
            "<a>&#65;&#x263a;&#0;</a>",
            "<a>&#xD800;</a>",
            "<a>&bogus;</a>",
            "<a>& b</a>",
            "<a>&amp</a>",
            "<a>]]></a>",
            "<a>]] ></a>",
            "<a><![CDATA[x<y&z]]></a>",
            "<a><![CDATA[unterminated</a>",
            "<a><!-- a -- b --></a>",
            "<a><!-- ok ---></a>",
            "<a><?xml bad?></a>",
            "<a><?target?></a>",
            "<a><?target   data with  spaces ?></a>",
            "<a>\u0001</a>",
            "<a>line1\r\nline2\rline3\n</a>",
            "<a\n  b=\"1\"\n>x</a\n>",
            "<p:a xmlns:p=\"urn:p\"><p:b/></p:a>",
            "<a xmlns=\"urn:d\"><b xmlns=\"\"><c/></b></a>",
            "<p:a/>",
            "<a p:x=\"1\"/>",
            "<a xmlns:p=\"urn:p\" xmlns:q=\"urn:p\" p:x=\"1\" q:x=\"2\"/>",
            "<a xmlns:p=\"\"/>",
            "<a xml:lang=\"en\" xmlns:xml=\"http://www.w3.org/XML/1998/namespace\"/>",
            "<a xml:lang=\"en\"/>",
            "<xmlns:a/>",
            "<a:b:c xmlns:a=\"urn:a\"/>",
            "<a xmlns:p=\"urn:p\"><p:b xmlns:q=\"urn:q\" q:x=\"1\"/></a>",
            "<!DOCTYPE a><a/>",
            "<!DOCTYPE a SYSTEM \"a.dtd\"><a/>",
            "<!DOCTYPE a SYSTEM \"http://example.invalid/a.dtd\"><a/>",
            "<!DOCTYPE a PUBLIC \"-//X//EN\" \"http://example.invalid/a.dtd\"><a/>",
            "<!DOCTYPE a [<!ENTITY e \"value\">]><a>&e;</a>",
            "<!DOCTYPE a [<!ENTITY e \"<b>in</b>\">]><a>&e;</a>",
            "<!DOCTYPE a [<!ENTITY e \"<b>\">]><a>&e;</b></a>",
            "<!DOCTYPE a [<!ENTITY e \"x&f;y\"><!ENTITY f \"F\">]><a>&e;</a>",
            "<!DOCTYPE a [<!ENTITY e \"&e;\">]><a>&e;</a>",
            "<!DOCTYPE a [<!ENTITY e \"1\"><!ENTITY e \"2\">]><a>&e;</a>",
            "<!DOCTYPE a [<!ENTITY e \"v&#38;#60;\">]><a x=\"&e;\">&e;</a>",
            "<!DOCTYPE a [<!ENTITY e \"a<b\">]><a x=\"&e;\"/>",
            "<!DOCTYPE a [<!ENTITY e SYSTEM \"http://example.invalid/e\">]><a>&e;</a>",
            "<!DOCTYPE a [<!ENTITY e SYSTEM \"e.txt\">]><a>[&e;]</a>",
            "<!DOCTYPE a [<!ENTITY e SYSTEM \"http://example.invalid/e\">]><a x=\"&e;\"/>",
            "<!DOCTYPE a [<!ENTITY % p SYSTEM \"http://example.invalid/p.dtd\"> %p;]><a>&undeclared;</a>",
            "<!DOCTYPE a SYSTEM \"a.dtd\"><a>&undeclared;</a>",
            "<?xml version=\"1.0\" standalone=\"yes\"?><!DOCTYPE a SYSTEM \"a.dtd\"><a>&undeclared;</a>",
            "<!DOCTYPE a [<!ENTITY % p \"<!ENTITY e 'from-pe'>\"> %p;]><a>&e;</a>",
            "<!DOCTYPE a [<!ENTITY % p \"x\"><!ENTITY e \"%p;\">]><a>&e;</a>",
            "<!DOCTYPE a [<!ATTLIST a d CDATA \"def\" t ID #IMPLIED n NMTOKENS \" x  y \">]><a t=\" id1 \"/>",
            "<!DOCTYPE a [<!ATTLIST a e (one|two) \"one\">]><a/>",
            "<!DOCTYPE a [<!ATTLIST a xmlns CDATA #FIXED \"urn:fixed\">]><a/>",
            "<!DOCTYPE a [<!ELEMENT a (b*)><!ELEMENT b (#PCDATA)>]><a>\n  <b> x </b>\n</a>",
            "<!DOCTYPE a [<!ELEMENT a ANY>]><a> <b/> </a>",
            "<!DOCTYPE a [<?dtdpi data?><!-- c -->]><a/>",
            "<!DOCTYPE a [<!NOTATION n SYSTEM \"n\"><!ENTITY u SYSTEM \"u\" NDATA n>]><a>&u;</a>",
            "<!DOCTYPE a [<!ENTITY a0 \"ha\"><!ENTITY a1 \"&a0;&a0;&a0;&a0;&a0;&a0;&a0;&a0;&a0;&a0;\">"
                    + "<!ENTITY a2 \"&a1;&a1;&a1;&a1;&a1;&a1;&a1;&a1;&a1;&a1;\">"
                    + "<!ENTITY a3 \"&a2;&a2;&a2;&a2;&a2;&a2;&a2;&a2;&a2;&a2;\">"
                    + "<!ENTITY a4 \"&a3;&a3;&a3;&a3;&a3;&a3;&a3;&a3;&a3;&a3;\">"
                    + "<!ENTITY a5 \"&a4;&a4;&a4;&a4;&a4;&a4;&a4;&a4;&a4;&a4;\">]><a>&a5;</a>",
            "<!DOCTYPE a><!DOCTYPE a><a/>",
            "<!DOCTYPE a [<!BOGUS>]><a/>",
            "<a/><!DOCTYPE a>",
            "<a>﻿</a>",
            "﻿<a/>",
            "<?xml version=\"1.1\"?><a>\u0085</a>",
            "<a>x</a >",
            "<a>x</ a>",
            "<a b=\"1\"c=\"2\"/>",
            "<aé/>",
            "<a>é ü 漢字 😀</a>",
            "<!DOCTYPE a [<!ENTITY a \"&b;\"><!ENTITY b \"x&a;\">]><a>&a;</a>",
            "<!DOCTYPE a [<!ENTITY a \"&a;\">]><a x=\"&a;\"/>",
            "<!DOCTYPE a [<!ENTITY e \"</a>\">]><a>&e;",
            "<!DOCTYPE a [<!ENTITY e \"text\">]><a>&e;more</a>",
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?><a/>",
            "<a>text at eof",
            "<a>text at eof\n",
            "<a><b>x</b>y",
            "<?xml version=\"1.0\" standalone=\"yes\"?><!DOCTYPE a [<!ENTITY e SYSTEM \"e.xml\">]><a>&e;</a>",
            "<!DOCTYPE a PUBLIC \"-//X//EN\"><a/>",
            "<!DOCTYPE a SYSTEM \"a.dtd\" [<!ENTITY % p SYSTEM \"p.ent\"> %p;]><a/>",
            "<a xmlns=\"http://www.w3.org/XML/1998/namespace\"/>",
            "<a xmlns:xmlns=\"urn:x\"/>",
            "<a xmlns:p=\"urn:p\" xmlns:p=\"urn:q\"/>",
            "<a>x]y]]z</a>",
            "<a>&#13;&#10;&#9;</a>",
            "<a>\n\n  \n</a>",
            "<?pi?><a/>",
            "<a/>\n\n<?pi x?>\n<!-- end -->\n",
            "<!-- only a comment -->",
            "<?xml version=\"1.0\"?>",
            "<a><b></b ></a>",
            "<a></a\n>",
            "<a x='\"' y=\"'\"/>",
            "<a x=\"&#60;\"/>",
            "<a x=\"&lt;\"/>",
            "<!DOCTYPE a [<!ATTLIST a x CDATA #FIXED \"f\" y CDATA #REQUIRED>]><a y=\"1\"/>",
            "<!DOCTYPE a [<!ATTLIST a x CDATA \"first\"><!ATTLIST a x CDATA \"second\">]><a/>",
            "<!DOCTYPE p:a [<!ATTLIST p:a xmlns:p CDATA \"urn:p\" p:x CDATA \"1\">]><p:a/>",
    };

    static final String[] NAMES = {"a", "b", "c", "p:a", "q:b", "x", "item", "z1"};
    static final String[] TEXT = {"t", " ", "\n", "  \n  ", "&amp;", "&lt;", "&#65;", "&#x1F600;",
            "&e;", "&f;", "&ext;", "&nope;", "x&y", "]]>", "é", "\r\n", "<![CDATA[c<d]]>",
            "<!--c-->", "<?pi d?>", "\u0001", "&#1;", ">", "\""};

    static String pick(Random r, String[] a) {
        return a[r.nextInt(a.length)];
    }

    static String randomDoc(Random r) {
        StringBuilder b = new StringBuilder();
        if (r.nextInt(3) == 0) {
            b.append("<?xml version=\"1.0\"?>");
        }
        if (r.nextInt(2) == 0) {
            b.append("<!DOCTYPE a [<!ENTITY e \"E<x/>\"><!ENTITY f \"F\">"
                    + "<!ENTITY ext SYSTEM \"ext.xml\"><!ATTLIST x d CDATA \"dv\">"
                    + (r.nextInt(2) == 0 ? "<!ELEMENT item (x*)>" : "") + "]>");
        }
        Deque<String> open = new ArrayDeque<>();
        b.append("<a xmlns:p=\"urn:p\"").append(r.nextInt(3) == 0 ? " xmlns=\"urn:d\"" : "")
                .append('>');
        open.push("a");
        int n = r.nextInt(25);
        for (int i = 0; i < n; i++) {
            switch (r.nextInt(8)) {
                case 0, 1 -> {
                    String t = pick(r, NAMES);
                    b.append('<').append(t);
                    if (r.nextInt(3) == 0) {
                        b.append(" k=\"").append(pick(r, new String[]{"v", "&f;", "a\tb", "&#10;", "&e;", "1&2"})).append('"');
                    }
                    if (r.nextInt(4) == 0) {
                        b.append("/>");
                    } else {
                        b.append('>');
                        open.push(t);
                    }
                }
                case 2 -> {
                    if (open.size() > 1) {
                        b.append("</").append(r.nextInt(15) == 0 ? "wrong" : open.pop()).append('>');
                    }
                }
                default -> b.append(pick(r, TEXT));
            }
        }
        while (!open.isEmpty()) {
            b.append("</").append(open.pop()).append('>');
        }
        if (r.nextInt(5) == 0) {
            b.append(pick(r, new String[]{"\n", "<!--x-->", "junk", "<b/>"}));
        }
        return b.toString();
    }

    public static void main(String[] args) throws Exception {
        Path out = Paths.get("crates/tika-core/tests/fixtures/java_sax_events.tsv");
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out, StandardCharsets.UTF_8))) {
            for (int i = 0; i < CASES.length; i++) {
                byte[] input = CASES[i].getBytes(StandardCharsets.UTF_8);
                w.print("case" + i + "\t" + hex(input) + "\t" + esc(run(input)) + "\n");
            }
            // encodings
            String[][] encoded = {
                    {"latin1", "ISO-8859-1", "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a>café \u0080</a>"},
                    {"cp1252", "windows-1252", "<?xml version=\"1.0\" encoding=\"windows-1252\"?><a>€</a>"},
                    {"utf16le", "UTF-16LE", "﻿<?xml version=\"1.0\" encoding=\"UTF-16\"?><a>é</a>"},
                    {"utf16be", "UTF-16BE", "﻿<a>é</a>"},
                    {"utf16le-nobom", "UTF-16LE", "<?xml version=\"1.0\" encoding=\"UTF-16LE\"?><a>x</a>"},
                    {"ascii", "ISO-8859-1", "<?xml version=\"1.0\" encoding=\"US-ASCII\"?><a>é</a>"},
                    {"badutf8", "ISO-8859-1", "<a>ok é bad</a>"},
                    {"badutf8-3", "ISO-8859-1", "<a>xâ\u0082</a>"},
                    {"sjis", "Shift_JIS", "<?xml version=\"1.0\" encoding=\"Shift_JIS\"?><a>日本</a>"},
                    {"ascii-late", "ISO-8859-1", "<?xml version=\"1.0\" encoding=\"US-ASCII\"?><a>"
                            + "x".repeat(9000) + "é</a>"},
                    {"utf8-late", "ISO-8859-1", "<a>" + "x".repeat(9000) + "é </a>"},
                    {"latin1-nodecl", "ISO-8859-1", "<a>café</a>"},
                    {"utf16le-decl8", "UTF-16LE", "<?xml version=\"1.0\" encoding=\"UTF-8\"?><a>x</a>"},
                    {"crlf", "ISO-8859-1", "<a\r\nb=\"1\r\n2\">x\r\ny\rz</a>"},
            };
            for (String[] e : encoded) {
                byte[] input = e[2].getBytes(e[1]);
                w.print(e[0] + "\t" + hex(input) + "\t" + esc(run(input)) + "\n");
            }
            if (args.length > 0) {
                try (DirectoryStream<Path> docs = Files.newDirectoryStream(Paths.get(args[0]))) {
                    List<Path> sorted = new ArrayList<>();
                    docs.forEach(sorted::add);
                    Collections.sort(sorted);
                    for (Path p : sorted) {
                        byte[] input = Files.readAllBytes(p);
                        w.print(p.getFileName() + "\t" + hex(input) + "\t" + esc(run(input)) + "\n");
                    }
                }
            }
            Random r = new Random(4242);
            for (int i = 0; i < 2000; i++) {
                byte[] input = randomDoc(r).getBytes(StandardCharsets.UTF_8);
                w.print("random" + i + "\t" + hex(input) + "\t" + esc(run(input)) + "\n");
            }
        }
    }
}
