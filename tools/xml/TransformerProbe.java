/*
 * SPDX-License-Identifier: Apache-2.0
 *
 * What the JDK's identity TransformerHandler (TikaCLI -x / -h) writes for
 * scripted SAX events. Output: crates/tika-core/tests/fixtures/jdk_transformer.txt,
 * replayed by crates/tika-core/tests/java_xml_serializer.rs (keep the scripts in step).
 *
 * Run from the repo root (Docker, see golden/README.md):
 *   MSYS_NO_PATHCONV=1 docker run --rm -v /mnt/c/projects/claude/tika-rs:/w \
 *     -v /mnt/c/projects/claude/tika-rs/tools/golden/dist:/d:ro -w /w eclipse-temurin:21-jdk \
 *     java -cp "/d/tika-app.jar:/d/lib/*" tools/xml/TransformerProbe.java \
 *     > crates/tika-core/tests/fixtures/jdk_transformer.txt
 */
import java.io.ByteArrayOutputStream;
import javax.xml.transform.OutputKeys;
import javax.xml.transform.Result;
import javax.xml.transform.sax.SAXTransformerFactory;
import javax.xml.transform.sax.TransformerHandler;
import javax.xml.transform.stream.StreamResult;

import org.apache.tika.sax.ExpandedTitleContentHandler;
import org.apache.tika.utils.XMLReaderUtils;
import org.xml.sax.ContentHandler;
import org.xml.sax.helpers.AttributesImpl;

public class TransformerProbe {
    static final String X = "http://www.w3.org/1999/xhtml";

    static AttributesImpl atts(String... kv) {
        AttributesImpl a = new AttributesImpl();
        for (int i = 0; i < kv.length; i += 2) {
            a.addAttribute("", kv[i], kv[i], "CDATA", kv[i + 1]);
        }
        return a;
    }

    static void chars(ContentHandler h, String s) throws Exception {
        h.characters(s.toCharArray(), 0, s.length());
    }

    static void ws(ContentHandler h, String s) throws Exception {
        h.ignorableWhitespace(s.toCharArray(), 0, s.length());
    }

    static void start(ContentHandler h, String n, AttributesImpl a) throws Exception {
        h.startElement(X, n, n, a);
    }

    static void end(ContentHandler h, String n) throws Exception {
        h.endElement(X, n, n);
    }

    /** A document as XHTMLContentHandler writes it, plus edge cases. */
    static void doc(ContentHandler h, String text, String attr) throws Exception {
        h.startDocument();
        h.startPrefixMapping("", X);
        start(h, "html", atts());
        ws(h, "\n");
        start(h, "head", atts());
        ws(h, "\n");
        start(h, "meta", atts("name", "k", "content", attr));
        end(h, "meta");
        ws(h, "\n");
        start(h, "title", atts());
        chars(h, "T&<>\"'");
        end(h, "title");
        ws(h, "\n");
        end(h, "head");
        ws(h, "\n");
        start(h, "body", atts());
        start(h, "p", atts("class", "c"));
        chars(h, text);
        end(h, "p");
        ws(h, "\n");
        start(h, "div", atts());
        start(h, "br", atts());
        end(h, "br");
        start(h, "img", atts("src", "a b.png", "alt", ""));
        end(h, "img");
        start(h, "p", atts());
        end(h, "p");
        chars(h, "tail");
        start(h, "b", atts());
        chars(h, "x");
        start(h, "i", atts());
        chars(h, "y");
        end(h, "i");
        end(h, "b");
        end(h, "div");
        ws(h, "\n");
        h.startPrefixMapping("o", "urn:o");
        AttributesImpl na = new AttributesImpl();
        na.addAttribute("urn:o", "z", "o:z", "CDATA", "1");
        h.startElement("urn:o", "q", "o:q", na);
        chars(h, "ns");
        h.endElement("urn:o", "q", "o:q");
        h.endPrefixMapping("o");
        h.startElement("", "plain", "plain", atts("a", "1"));
        chars(h, "np");
        h.endElement("", "plain", "plain");
        start(h, "script", atts());
        chars(h, "if (a < b && c > d) {}");
        end(h, "script");
        start(h, "pre", atts());
        chars(h, "  a\n  b");
        end(h, "pre");
        end(h, "body");
        end(h, "html");
        h.endPrefixMapping("");
        h.endDocument();
    }

    /** An empty title, as XHTMLContentHandler writes one. */
    static void emptyTitle(ContentHandler h) throws Exception {
        h.startDocument();
        h.startPrefixMapping("", X);
        start(h, "html", atts());
        ws(h, "\n");
        start(h, "head", atts());
        ws(h, "\n");
        start(h, "title", atts());
        chars(h, "");
        end(h, "title");
        ws(h, "\n");
        end(h, "head");
        ws(h, "\n");
        start(h, "body", atts());
        chars(h, "");
        end(h, "body");
        end(h, "html");
        h.endPrefixMapping("");
        h.endDocument();
    }

    /** Processing instructions, xml:space, an undeclared namespace, text outside the root. */
    static void misc(ContentHandler h) throws Exception {
        h.startDocument();
        h.processingInstruction("pi", "top");
        h.startElement(X, "root", "root", atts());
        h.processingInstruction("a", "b ?> c");
        h.processingInstruction("e", "");
        h.processingInstruction("s", " lead");
        chars(h, "t1");
        start(h, "k", atts("xml:space", "preserve"));
        chars(h, "\n  kept  \n");
        start(h, "k2", atts());
        chars(h, " in ");
        end(h, "k2");
        end(h, "k");
        start(h, "u", atts());
        h.startElement("urn:u", "v", "u:v", atts());
        h.endElement("urn:u", "v", "u:v");
        end(h, "u");
        h.processingInstruction(Result.PI_DISABLE_OUTPUT_ESCAPING, "");
        chars(h, "<raw&>");
        h.processingInstruction(Result.PI_ENABLE_OUTPUT_ESCAPING, "");
        chars(h, "<esc&>");
        h.endElement(X, "root", "root");
        chars(h, "after\ré");
        h.endDocument();
    }

    interface Script {
        void run(ContentHandler h) throws Exception;
    }

    static void run(String label, String method, boolean indent, String enc, boolean title,
            Script script) {
        System.out.println("=== " + label);
        try {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            SAXTransformerFactory f = XMLReaderUtils.getSAXTransformerFactory();
            TransformerHandler th = f.newTransformerHandler();
            th.getTransformer().setOutputProperty(OutputKeys.METHOD, method);
            th.getTransformer().setOutputProperty(OutputKeys.INDENT, indent ? "yes" : "no");
            if (enc != null) {
                th.getTransformer().setOutputProperty(OutputKeys.ENCODING, enc);
            }
            th.setResult(new StreamResult(out));
            ContentHandler h = title ? new ExpandedTitleContentHandler(th) : th;
            script.run(h);
            System.out.println(hex(out.toByteArray()));
        } catch (Throwable e) {
            System.out.println("ERROR " + e.getMessage());
        }
    }

    /** Printable ASCII as is, a line break as {n} plus a real one, other bytes as {xx}. */
    static String hex(byte[] b) {
        StringBuilder sb = new StringBuilder();
        for (byte x : b) {
            int c = x & 0xff;
            if (c >= 0x20 && c < 0x7f && c != '{') {
                sb.append((char) c);
            } else if (c == '\n') {
                sb.append("{n}\n");
            } else {
                sb.append(String.format("{%02x}", c));
            }
        }
        return sb.toString();
    }

    public static void main(String[] a) {
        String text = "a&b<c>d\"e'f é 😀 \t|\r|\n|   \u007f \u0085   ]]> €";
        String attr = "v&<>\"' \t|\n|\r| é 😀  ";
        for (String m : new String[]{"xml", "html"}) {
            boolean t = m.equals("html");
            run(m + " indent=no", m, false, null, t, h -> doc(h, text, attr));
            run(m + " indent=yes", m, true, null, t, h -> doc(h, text, attr));
            run(m + " ISO-8859-1", m, false, "ISO-8859-1", t, h -> doc(h, text, attr));
            run(m + " US-ASCII", m, false, "US-ASCII", t, h -> doc(h, text, attr));
            run(m + " UTF-16", m, false, "UTF-16", t, h -> doc(h, "x", "y"));
            run(m + " utf-8", m, false, "utf-8", t, h -> doc(h, "x", "y"));
            run(m + " latin1", m, false, "latin1", t, h -> doc(h, "x", "y"));
            run(m + " nul", m, false, null, t, h -> doc(h, "a\u0000b", "y"));
            run(m + " ctl1", m, false, null, t, h -> doc(h, "a\u0001b", "y"));
            run(m + " ctl1-attr", m, false, null, t, h -> doc(h, "x", "a\u0001b"));
            run(m + " del-attr", m, false, "US-ASCII", t, h -> doc(h, "x", "\u007f\u0085"));
            run(m + " notitle", m, false, null, false, h -> doc(h, "x", "y"));
            run(m + " empty-title", m, false, null, t, TransformerProbe::emptyTitle);
            run(m + " empty-title indent=yes", m, true, null, t, TransformerProbe::emptyTitle);
            run(m + " empty-title plain", m, false, null, false, TransformerProbe::emptyTitle);
            run(m + " empty-title plain indent=yes", m, true, null, false,
                    TransformerProbe::emptyTitle);
            run(m + " misc", m, false, null, false, TransformerProbe::misc);
            run(m + " misc indent=yes", m, true, null, false, TransformerProbe::misc);
        }
        run("xml nul indent=yes", "xml", true, null, false, h -> doc(h, "a\u0000b", "y"));
        run("html indent=yes notitle", "html", true, null, false, h -> doc(h, "x", "y"));
    }
}
