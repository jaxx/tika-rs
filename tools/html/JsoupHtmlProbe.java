// SPDX-License-Identifier: Apache-2.0
//
// jsoup 1.24.1's serialization (prettyPrint off, as Readability sets it)
// for the inputs of crates/tika-jsoup/tests/fixtures/java_jsoup_events.tsv,
// parsed both ways the port parses: with JSoupParser's tag set and with
// jsoup's defaults (Jsoup.parse(html, base), as tika-readability's tests
// do). Writes crates/tika-jsoup/tests/fixtures/java_jsoup_html.tsv:
//   name <TAB> tika-tagset outerHtml <TAB> default outerHtml
// escaped as the events probe escapes (\\ \t \n \r \0).
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/html/JsoupHtmlProbe.java
// With arguments, prints both serializations of each argument instead.
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

import org.jsoup.Jsoup;
import org.jsoup.nodes.Document;
import org.jsoup.parser.Parser;
import org.jsoup.parser.Tag;
import org.jsoup.parser.TagSet;

public class JsoupHtmlProbe {
    static String escape(String s) {
        StringBuilder sb = new StringBuilder();
        for (char c : s.toCharArray()) {
            switch (c) {
                case '\\' -> sb.append("\\\\");
                case '\t' -> sb.append("\\t");
                case '\n' -> sb.append("\\n");
                case '\r' -> sb.append("\\r");
                case '\0' -> sb.append("\\0");
                default -> sb.append(c);
            }
        }
        return sb.toString();
    }

    static String unescape(String s) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c != '\\' || i + 1 == s.length()) {
                sb.append(c);
                continue;
            }
            char n = s.charAt(++i);
            switch (n) {
                case 't' -> sb.append('\t');
                case 'n' -> sb.append('\n');
                case 'r' -> sb.append('\r');
                case '0' -> sb.append('\0');
                default -> sb.append(n);
            }
        }
        return sb.toString();
    }

    static TagSet tikaTags() throws Exception {
        TagSet tags = TagSet.Html();
        for (String line : new String(org.apache.tika.parser.html.JSoupParser.class
                .getResourceAsStream("self-closeable-tags.txt").readAllBytes(),
                StandardCharsets.UTF_8).split("\n")) {
            if (!line.startsWith("#") && !line.trim().isEmpty()) {
                tags.valueOf(line.trim(), Parser.NamespaceHtml).set(Tag.SelfClose);
            }
        }
        return tags;
    }

    static String html(Document d) {
        d.outputSettings().prettyPrint(false);
        return d.outerHtml();
    }

    public static void main(String[] args) throws Exception {
        TagSet tags = tikaTags();
        if (args.length > 0) {
            for (String s : args) {
                System.out.println("== " + s);
                System.out.println("tika:    " + html(Jsoup.parse(s, Parser.htmlParser().tagSet(new TagSet(tags)))));
                System.out.println("default: " + html(Jsoup.parse(s, "http://fakehost/test/page.html")));
            }
            return;
        }
        Path in = Path.of("crates/tika-jsoup/tests/fixtures/java_jsoup_events.tsv");
        List<String> out = new ArrayList<>();
        for (String line : Files.readAllLines(in, StandardCharsets.UTF_8)) {
            if (line.isEmpty()) {
                continue;
            }
            String[] f = line.split("\t", -1);
            String html = unescape(f[1]);
            String tika = html(Jsoup.parse(html, Parser.htmlParser().tagSet(new TagSet(tags))));
            String dflt = html(Jsoup.parse(html, "http://fakehost/test/page.html"));
            out.add(f[0] + "\t" + escape(tika) + "\t" + escape(dflt));
        }
        Files.write(Path.of("crates/tika-jsoup/tests/fixtures/java_jsoup_html.tsv"), out, StandardCharsets.UTF_8);
        System.out.println(out.size() + " documents");
    }
}
