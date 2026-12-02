// SPDX-License-Identifier: Apache-2.0
//
// Random delimited-text inputs through commons-csv (CSVFormat.EXCEL), Tika's
// CSVSniffer and TextAndCSVParser; writes
// crates/tika-parser-text/tests/fixtures/java_csv_probe.tsv, which
// crates/tika-parser-text/tests/java_csv_parity.rs replays.
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/text/CommonsCsvProbe.java
import java.io.*;
import java.lang.reflect.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

import org.apache.commons.csv.CSVFormat;
import org.apache.commons.csv.CSVParser;
import org.apache.commons.csv.CSVRecord;
import org.apache.tika.io.TikaInputStream;
import org.apache.tika.metadata.HttpHeaders;
import org.apache.tika.metadata.Metadata;
import org.apache.tika.parser.ParseContext;
import org.apache.tika.parser.csv.CSVResult;
import org.apache.tika.parser.csv.TextAndCSVParser;
import org.apache.tika.sax.ToXMLContentHandler;

public class CommonsCsvProbe {
    static final String LEX_ALPHABET = "ab,;\t\"\n\r  ";
    static final String SNIFF_ALPHABET = "abc,,;;\t\t||\"\n\n\r ";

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

    static String random(Random r, String alphabet, int maxLen) {
        int n = r.nextInt(maxLen + 1);
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < n; i++) {
            b.append(alphabet.charAt(r.nextInt(alphabet.length())));
        }
        return b.toString();
    }

    /** Rows of cells: some quoted (with delimiters, quotes, line ends inside), some noise. */
    static String table(Random r) {
        char d = ",;\t|:".charAt(r.nextInt(5));
        int rows = 2 + r.nextInt(12);
        int cols = 2 + r.nextInt(4);
        String eol = r.nextBoolean() ? "\n" : "\r\n";
        StringBuilder b = new StringBuilder();
        for (int row = 0; row < rows; row++) {
            int n = r.nextInt(10) == 0 ? 1 + r.nextInt(6) : cols;
            for (int c = 0; c < n; c++) {
                if (c > 0) b.append(d);
                String cell = random(r, "abcé xyz", 6);
                if (r.nextInt(4) == 0) {
                    String inner = cell + (r.nextBoolean() ? String.valueOf(d) : "")
                            + (r.nextInt(3) == 0 ? "\"\"" : "") + (r.nextInt(5) == 0 ? eol : "");
                    b.append('"').append(inner).append('"');
                    if (r.nextInt(8) == 0) b.append("  ");
                } else {
                    b.append(cell);
                }
                if (r.nextInt(30) == 0) b.append('"');
            }
            if (row < rows - 1 || r.nextBoolean()) b.append(eol);
            if (r.nextInt(12) == 0) b.append(eol);
        }
        return b.toString();
    }

    public static void main(String[] args) throws Exception {
        Random r = new Random(4242);
        StringBuilder out = new StringBuilder();
        // lexer: records, cells joined by \u001F, records by \u001E
        char[] delimiters = {',', ';', '\t'};
        for (int i = 0; i < 3000; i++) {
            String in = random(r, LEX_ALPHABET, 40);
            char d = delimiters[i % 3];
            StringBuilder recs = new StringBuilder();
            int nrec = 0;
            String err = "";
            try (CSVParser p = CSVParser.builder().setReader(new StringReader(in))
                    .setFormat(CSVFormat.EXCEL.builder().setDelimiter(d).get()).get()) {
                for (CSVRecord rec : p) {
                    if (nrec++ > 0) recs.append('\u001E');
                    recs.append(String.join("\u001F", rec.values()));
                }
            } catch (Exception e) {
                err = e.getClass().getName();
            }
            out.append("lex\t").append(esc(in)).append('\t').append(esc(String.valueOf(d)))
               .append('\t').append(esc(recs.toString())).append('\t').append(err).append('\n');
        }
        // sniffer: every result, in order
        Class<?> cls = Class.forName("org.apache.tika.parser.csv.CSVSniffer");
        Constructor<?> ctor = cls.getDeclaredConstructor(int.class, Set.class, double.class);
        ctor.setAccessible(true);
        Method sniff = cls.getDeclaredMethod("sniff", Reader.class);
        sniff.setAccessible(true);
        Set<Character> delims = new LinkedHashSet<>(List.of(',', ';', '\t', '|'));
        for (int i = 0; i < 3000; i++) {
            String in = random(r, SNIFF_ALPHABET, 80);
            int markLimit = i % 5 == 0 ? 1 + r.nextInt(40) : 10000;
            Object sniffer = ctor.newInstance(markLimit, delims, 0.5);
            @SuppressWarnings("unchecked")
            List<CSVResult> results = (List<CSVResult>) sniff.invoke(sniffer,
                    new BufferedReader(new StringReader(in)));
            StringBuilder b = new StringBuilder();
            for (CSVResult res : results) {
                if (b.length() > 0) b.append(' ');
                b.append((int) res.getDelimiter().charValue()).append('=')
                 .append(Double.doubleToLongBits(res.getConfidence()));
            }
            out.append("sniff\t").append(esc(in)).append('\t').append(markLimit)
               .append('\t').append(b).append('\n');
        }
        // the parser, end to end (UTF-8 bytes, the default encoding chain)
        TextAndCSVParser parser = new TextAndCSVParser();
        for (int i = 0; i < 1500; i++) {
            String in = i % 4 == 0 ? random(r, SNIFF_ALPHABET, 120) : table(r);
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
            String body = b0 < 0 ? "" : xml.substring(b0);
            out.append("parse\t").append(esc(in)).append('\t')
               .append(m.get(HttpHeaders.CONTENT_TYPE)).append('\t')
               .append(m.get(TextAndCSVParser.DELIMITER_PROPERTY)).append('\t')
               .append(m.get(TextAndCSVParser.NUM_COLUMNS)).append('\t')
               .append(m.get(TextAndCSVParser.NUM_ROWS)).append('\t')
               .append(esc(body)).append('\t').append(err).append('\n');
        }
        Files.writeString(Paths.get("crates/tika-parser-text/tests/fixtures/java_csv_probe.tsv"),
                out.toString(), StandardCharsets.UTF_8);
        System.out.println("wrote " + out.length() + " chars");
    }
}
