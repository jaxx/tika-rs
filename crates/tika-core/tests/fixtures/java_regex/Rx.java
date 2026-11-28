import java.nio.file.*;
import java.util.*;
import java.util.regex.*;

public class Rx {
    static String decode(String s) {
        StringBuilder b = new StringBuilder();
        int i = 0;
        while (i < s.length()) {
            if (s.startsWith("{U+", i)) {
                int e = s.indexOf('}', i);
                b.appendCodePoint(Integer.parseInt(s.substring(i + 3, e), 16));
                i = e + 1;
            } else {
                b.append(s.charAt(i++));
            }
        }
        return b.toString();
    }
    static String enc(String s) {
        if (s == null) return "<null>";
        StringBuilder b = new StringBuilder();
        s.codePoints().forEach(c -> {
            if (c < 0x20 || c == 0x7F || (c >= 0x80 && c < 0xA0) || c == 0x2028 || c == 0x2029 || c == '{' || c == '|')
                b.append("{U+").append(Integer.toHexString(c).toUpperCase()).append('}');
            else b.appendCodePoint(c);
        });
        return b.toString();
    }
    public static void main(String[] a) throws Exception {
        StringBuilder out = new StringBuilder();
        for (String line : Files.readAllLines(Paths.get("/w/cases.tsv"))) {
            String[] f = line.split("\t", -1);
            int flags = Integer.parseInt(f[0]);
            String pattern = decode(f[1]), text = decode(f[2]);
            out.append(line).append('\t');
            Pattern p;
            try {
                p = Pattern.compile(pattern, flags);
            } catch (PatternSyntaxException e) {
                out.append("ERROR\n");
                continue;
            }
            Matcher m = p.matcher(text);
            out.append(m.matches()).append('\t').append(m.reset().lookingAt()).append('\t');
            m.reset();
            List<String> found = new ArrayList<>();
            while (m.find()) {
                StringBuilder g = new StringBuilder();
                for (int i = 0; i <= m.groupCount(); i++) {
                    if (i > 0) g.append('|');
                    g.append(enc(m.group(i)));
                }
                found.add(g.toString());
            }
            out.append(String.join(" ; ", found)).append('\n');
        }
        Files.writeString(Paths.get("/w/java_regex.tsv"), out.toString());
    }
}
