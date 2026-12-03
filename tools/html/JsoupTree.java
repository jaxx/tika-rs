// SPDX-License-Identifier: Apache-2.0
//
// Prints jsoup's tree (node names, classes, attributes) for each HTML
// argument, parsed as JSoupParser parses: for checking jsoup's behaviour
// while working on crates/tika-parser-html.
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/html/JsoupTree.java '<p>a' ...
import java.nio.charset.StandardCharsets;

import org.jsoup.Jsoup;
import org.jsoup.nodes.*;
import org.jsoup.parser.Parser;
import org.jsoup.parser.Tag;
import org.jsoup.parser.TagSet;

public class JsoupTree {
    static void dump(Node n, String indent) {
        StringBuilder a = new StringBuilder();
        if (!(n instanceof TextNode) && !(n instanceof DataNode)) {
            for (Attribute x : n.attributes()) {
                a.append(" [").append(x.getKey()).append('=').append(x.getValue()).append(']');
            }
        }
        String text = n instanceof TextNode t ? " " + t.getWholeText().replace("\n", "\\n").replace("\r", "\\r")
                : n instanceof DataNode d ? " " + d.getWholeData() : "";
        System.out.println(indent + n.nodeName() + " (" + n.getClass().getSimpleName() + ")" + a + text);
        for (Node c : n.childNodes()) {
            dump(c, indent + "  ");
        }
    }

    public static void main(String[] args) throws Exception {
        TagSet tags = TagSet.Html();
        for (String line : new String(org.apache.tika.parser.html.JSoupParser.class
                .getResourceAsStream("self-closeable-tags.txt").readAllBytes(),
                StandardCharsets.UTF_8).split("\n")) {
            if (!line.startsWith("#") && !line.trim().isEmpty()) {
                tags.valueOf(line.trim(), Parser.NamespaceHtml).set(Tag.SelfClose);
            }
        }
        for (String s : args) {
            System.out.println("== " + s);
            dump(Jsoup.parse(s, Parser.htmlParser().tagSet(new TagSet(tags))), "");
        }
    }
}
