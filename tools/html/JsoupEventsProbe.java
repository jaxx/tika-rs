// SPDX-License-Identifier: Apache-2.0
//
// The SAX events JSoupParser's TikaNodeFilter sends for a jsoup document,
// parsed as JSoupParser parses (html parser, the self-closeable tag set),
// for the html module's fixtures (decoded as UTF-8) and random tag soup.
// Writes crates/tika-parser-html/tests/fixtures/java_jsoup_events.tsv
// (name, input, events; escaped), which
// crates/tika-parser-html/tests/java_jsoup_events_parity.rs replays.
//   docker run --rm -v <tika-rs>:/w -v <tika>:/tika -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/html/JsoupEventsProbe.java
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

import org.jsoup.Jsoup;
import org.jsoup.nodes.*;
import org.jsoup.parser.Parser;
import org.jsoup.parser.Tag;
import org.jsoup.parser.TagSet;
import org.jsoup.select.NodeFilter;
import org.jsoup.select.NodeTraversor;

public class JsoupEventsProbe {
    static final String[] TAGS = {"html", "head", "body", "title", "p", "div", "span", "table",
            "tr", "td", "th", "tbody", "thead", "caption", "colgroup", "col", "ul", "ol", "li", "dl",
            "dd", "a", "b", "i", "em", "strong", "script", "style", "textarea", "br", "img", "image",
            "input", "hr", "meta", "link", "base", "svg", "path", "circle", "foreignObject", "math",
            "mi", "template", "select", "option", "optgroup", "form", "button", "frameset", "frame",
            "noscript", "noframes", "iframe", "pre", "listing", "plaintext", "xmp", "foo", "my-tag",
            "h1", "h2", "font", "center", "nobr", "object", "param", "embed", "area", "map", "wbr",
            "label", "fieldset", "legend", "blockquote", "address", "article", "section", "nav",
            "header", "footer", "main", "figure", "source", "video", "ruby", "rt", "rp", "sup",
            "small", "u", "s", "strike", "tt", "big", "code", "kbd", "q", "abbr", "isindex", "keygen",
            "applet", "marquee", "menu", "dir", "summary", "details", "dialog", "search"};
    static final String[] ATTRS = {"id", "class", "href", "src", "Name", "content", "http-equiv",
            "lang", "style", "title", "alt", "data-x", "xmlns", "xlink:href", "viewBox", "srcdoc",
            "type", "value", "selected", "ID"};
    static final String[] TEXT = {"a", "b c", " ", "  \n ", "\t", "&amp;", "&lt;", "&copy",
            "&nbsp;", "&#65;", "&#x263a;", "&bogus;", "x<y", "x > y", "é", "\u0000", "\r\n", "1 & 2",
            "&ampx", "--", "]]>", "\"q\""};

    static String esc(String s) {
        StringBuilder b = new StringBuilder();
        for (char c : s.toCharArray()) {
            switch (c) {
                case '\\' -> b.append("\\\\");
                case '\t' -> b.append("\\t");
                case '\n' -> b.append("\\n");
                case '\r' -> b.append("\\r");
                case '\0' -> b.append("\\0");
                default -> b.append(c);
            }
        }
        return b.toString();
    }

    static String pick(Random r, String[] a) {
        return a[r.nextInt(a.length)];
    }

    static String tag(Random r) {
        String t = pick(r, TAGS);
        return r.nextInt(5) == 0 ? t.toUpperCase(Locale.ROOT) : t;
    }

    static String doc(Random r) {
        StringBuilder b = new StringBuilder();
        if (r.nextInt(3) == 0) {
            b.append(pick(r, new String[]{"<!DOCTYPE html>", "<!doctype HTML>",
                    "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd\">",
                    "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\">",
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>", "<!DOCTYPE>", "<!DOCTYPE html SYSTEM \"about:legacy-compat\">"}));
        }
        int n = r.nextInt(30);
        for (int i = 0; i < n; i++) {
            switch (r.nextInt(10)) {
                case 0, 1, 2 -> {
                    b.append('<').append(tag(r));
                    int na = r.nextInt(4) == 0 ? 1 + r.nextInt(3) : 0;
                    for (int a = 0; a < na; a++) {
                        b.append(' ').append(pick(r, ATTRS));
                        switch (r.nextInt(4)) {
                            case 0 -> { }
                            case 1 -> b.append("=v").append(r.nextInt(9));
                            case 2 -> b.append("=\"").append(pick(r, TEXT)).append('"');
                            default -> b.append("='data:image/gif;base64,R0lGODlh'");
                        }
                    }
                    b.append(r.nextInt(4) == 0 ? "/>" : r.nextInt(8) == 0 ? " />" : ">");
                }
                case 3, 4 -> b.append("</").append(tag(r)).append('>');
                case 5 -> b.append(pick(r, new String[]{"<!-- c -->", "<!---->", "<![CDATA[x<y]]>",
                        "<!-- a -- b -->", "<?pi x?>", "<!x>", "</>", "< p>", "<a<b>", "<!--"}));
                default -> b.append(pick(r, TEXT));
            }
        }
        return b.toString();
    }

    static String events(Document document) {
        StringBuilder out = new StringBuilder();
        NodeTraversor.filter(new NodeFilter() {
            public FilterResult head(Node node, int depth) {
                if (node instanceof TextNode t) {
                    if (!t.getWholeText().isEmpty()) out.append("T ").append(t.getWholeText()).append('\n');
                    return FilterResult.CONTINUE;
                } else if (node instanceof DataNode d) {
                    if (!d.getWholeData().isEmpty()) out.append("D ").append(d.getWholeData()).append('\n');
                    return FilterResult.CONTINUE;
                } else if (node instanceof Comment c) {
                    String data = c.getData();
                    if (data != null && data.startsWith("[CDATA[")) {
                        int end = data.endsWith("]]") ? data.length() - 2 : data.length();
                        if (end > 7) out.append("T ").append(data, 7, end).append('\n');
                        return FilterResult.SKIP_ENTIRELY;
                    }
                }
                out.append("S ").append(node.nodeName()).append('\n');
                for (Attribute a : node.attributes()) {
                    out.append("A ").append(a.getKey()).append('=').append(a.getValue()).append('\n');
                }
                return FilterResult.CONTINUE;
            }

            public FilterResult tail(Node node, int depth) {
                if (!(node instanceof TextNode) && !(node instanceof DataNode)) {
                    out.append("E ").append(node.nodeName()).append('\n');
                }
                return FilterResult.CONTINUE;
            }
        }, document);
        return out.toString();
    }

    public static void main(String[] args) throws Exception {
        TagSet selfCloseable = TagSet.Html();
        for (String line : new String(org.apache.tika.parser.html.JSoupParser.class
                .getResourceAsStream("self-closeable-tags.txt").readAllBytes(),
                StandardCharsets.UTF_8).split("\n")) {
            if (line.startsWith("#") || line.trim().isEmpty()) continue;
            selfCloseable.valueOf(line.trim(), Parser.NamespaceHtml).set(Tag.SelfClose);
        }
        StringBuilder out = new StringBuilder();
        List<String[]> inputs = new ArrayList<>();
        for (String dir : args) {
            File[] files = new File(dir).listFiles();
            Arrays.sort(files);
            for (File f : files) {
                if (f.getName().endsWith(".html") || f.getName().endsWith(".mhtml")) {
                    inputs.add(new String[]{f.getName(),
                            new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8)});
                }
            }
        }
        Random r = new Random(3);
        for (int i = 0; i < 3000; i++) inputs.add(new String[]{"random-" + i, doc(r)});
        for (String[] in : inputs) {
            Document d = Jsoup.parse(in[1], Parser.htmlParser().tagSet(new TagSet(selfCloseable)));
            d.quirksMode(Document.QuirksMode.quirks);
            out.append(in[0]).append('\t').append(esc(in[1])).append('\t')
               .append(esc(events(d))).append('\n');
        }
        Files.writeString(Paths.get("crates/tika-parser-html/tests/fixtures/java_jsoup_events.tsv"),
                out.toString(), StandardCharsets.UTF_8);
        System.out.println("wrote " + inputs.size() + " documents");
    }
}
