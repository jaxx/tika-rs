// SPDX-License-Identifier: Apache-2.0
//
// java.net.URL as HtmlHandler uses it: new URL(spec), new URL(base, spec)
// and toExternalForm(), plus new URL(protocol, host, port, path + query),
// for fixed and random (base, spec) pairs. Writes
// crates/tika-core/tests/fixtures/java_url_probe.tsv (base, spec, absolute,
// resolved, query-form; ! for MalformedURLException), which
// crates/tika-core/tests/java_net_url_parity.rs replays.
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java tools/html/UrlProbe.java
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

public class UrlProbe {
    static final String[] BASES = {"http://a/b/c/d;p?q", "http://a/b/c/d;p?q#f", "http://a",
            "http://a/", "https://user@host:8080/dir/file.html", "http://[::1]:80/x/y",
            "file:/tmp/a.html", "file:///C:/dir/a.html", "ftp://h/p/", "mailto:a@b",
            "http://a/b/../c/./d", "HTTP://Host/Path", "url:http://a/b/", " http://a/b ",
            "jar:file:/x.jar!/a/b", "http://u@v@w/p", "http://h:/p", "http://h?q", "foo:bar",
            "c:\\dir\\file.html", "testHTML.html", "http://a/b/c/", "http://a//b//c"};
    static final String[] PARTS = {"g", "./", "../", ".", "..", "/", "//", "?", "#", "x", "y/",
            "?q=1", "#s", ";p", "http:", "https://n/", "%20", " ", "\\", "a@b", ":", "mailto:", "~",
            "file:", "data:,", "/./", "/../", "javascript:", "é"};
    static final String[] SPECS = {"g", "./g", "g/", "/g", "//g", "?y", "g?y", "#s", "g#s",
            "g?y#s", ";x", "g;x", "", ".", "./", "..", "../", "../g", "../..", "../../", "../../g",
            "../../../g", "../../../../g", "/./g", "/../g", "g.", ".g", "g..", "..g", "./../g",
            "./g/.", "g/./h", "g/../h", "g;x=1/./y", "g;x=1/../y", "g?y/./x", "g?y/../x", "g#s/./x",
            "g#s/../x", "http:g", "http:", "https:g", "//h:81/p", "//[::2]/p", "//h:x/p", "  g  ",
            "url:g", "URL:http://z/", "a/b/../../..", "?", "#", "mailto:x@y", "javascript:void(0)",
            "data:image/gif;base64,R0lGODlh", "ftp://f/", "\\x", "ab:c", "1a:b", "a+b.c-d:e"};

    static String run(java.util.concurrent.Callable<String> c) {
        try {
            return c.call();
        } catch (Exception e) {
            return "!";
        }
    }

    static String esc(String s) {
        return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n");
    }

    public static void main(String[] args) throws Exception {
        List<String[]> pairs = new ArrayList<>();
        for (String b : BASES) {
            for (String s : SPECS) {
                pairs.add(new String[]{b, s});
            }
        }
        Random r = new Random(7);
        for (int i = 0; i < 3000; i++) {
            String b = BASES[r.nextInt(BASES.length)];
            StringBuilder s = new StringBuilder();
            int n = 1 + r.nextInt(5);
            for (int j = 0; j < n; j++) {
                s.append(PARTS[r.nextInt(PARTS.length)]);
            }
            pairs.add(new String[]{b, s.toString()});
        }
        StringBuilder out = new StringBuilder();
        for (String[] p : pairs) {
            String b = p[0];
            String s = p[1];
            String absolute = run(() -> new URL(s).toExternalForm());
            String resolved = run(() -> new URL(new URL(b), s).toExternalForm());
            String query = run(() -> {
                URL u = new URL(b);
                return new URL(u.getProtocol(), u.getHost(), u.getPort(), u.getPath() + s)
                        .toExternalForm();
            });
            out.append(esc(b)).append('\t').append(esc(s)).append('\t').append(esc(absolute))
                    .append('\t').append(esc(resolved)).append('\t').append(esc(query)).append('\n');
        }
        Files.writeString(Paths.get("crates/tika-core/tests/fixtures/java_url_probe.tsv"),
                out.toString(), StandardCharsets.UTF_8);
        System.out.println("wrote " + pairs.size());
    }
}
