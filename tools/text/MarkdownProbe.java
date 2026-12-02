// SPDX-License-Identifier: Apache-2.0
//
// Random Markdown through Tika's MarkdownParser (commonmark-java with the GFM
// tables and strikethrough extensions); writes
// crates/tika-parser-text/tests/fixtures/java_markdown_probe.tsv, which
// crates/tika-parser-text/tests/java_markdown_parity.rs replays.
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/text/MarkdownProbe.java
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

import org.apache.tika.io.TikaInputStream;
import org.apache.tika.metadata.Metadata;
import org.apache.tika.parser.ParseContext;
import org.apache.tika.parser.markdown.MarkdownParser;
import org.apache.tika.sax.ToXMLContentHandler;

public class MarkdownProbe {
    static final String[] BLOCK = {"", "", "", "# ", "## ", "###### ", "####### ", "> ", "> > ",
            "- ", "* ", "+ ", "1. ", "3) ", "  - ", "    ", "\t", "```", "```java x=\"y\"", "~~~",
            "***", "---", "___", "=== ", "| ", "|---|:-:|--:|", "<div>", "<!-- c -->",
            "[ref]: /url \"title\"", "  ", "10. "};
    static final String[] INLINE = {"a", "b c", "word", " ", "  ", "*", "**", "_", "__", "~",
            "~~", "`", "``", "[", "]", "](", ")", "(/u \"t\")", "![", "<", ">", "&amp;", "&#35;",
            "&copy;", "\\", "\\*", "http://x.y", "<http://a.b/c>", "<a@b.co>", "\"q\"", "|",
            "<b>", "</b>", "é", "[ref]", "[x][ref]", "!", "  \n", "\\\n"};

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

    static String doc(Random r) {
        StringBuilder b = new StringBuilder();
        int lines = 1 + r.nextInt(8);
        for (int l = 0; l < lines; l++) {
            b.append(BLOCK[r.nextInt(BLOCK.length)]);
            int n = r.nextInt(7);
            for (int i = 0; i < n; i++) {
                b.append(INLINE[r.nextInt(INLINE.length)]);
            }
            b.append('\n');
            if (r.nextInt(4) == 0) b.append('\n');
        }
        return b.toString();
    }

    public static void main(String[] args) throws Exception {
        Random r = new Random(77);
        MarkdownParser parser = new MarkdownParser();
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < 3000; i++) {
            String in = doc(r);
            Metadata m = new Metadata();
            ToXMLContentHandler h = new ToXMLContentHandler();
            String err = "";
            try (TikaInputStream tis = TikaInputStream.get(in.getBytes(StandardCharsets.UTF_8))) {
                parser.parse(tis, h, m, new ParseContext());
            } catch (Exception e) {
                err = e.getClass().getName();
            }
            String xml = h.toString();
            int b0 = xml.indexOf("<body>");
            out.append(esc(in)).append('\t').append(esc(b0 < 0 ? "" : xml.substring(b0)))
               .append('\t').append(err).append('\n');
        }
        Files.writeString(Paths.get("crates/tika-parser-text/tests/fixtures/java_markdown_probe.tsv"),
                out.toString(), StandardCharsets.UTF_8);
        System.out.println("wrote " + out.length() + " chars");
    }
}
