// SPDX-License-Identifier: Apache-2.0
//
// Random bytes through Tika's Latin1StringsParser; writes
// crates/tika-parser-text/tests/fixtures/java_latin1_strings_probe.tsv
// (input as hex, then the XHTML), which
// crates/tika-parser-text/tests/java_latin1_strings_parity.rs replays.
// A few inputs are past the parser's 64 KiB buffers, with the UTF-8 lead
// bytes and zeros placed at the buffer's edge.
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/text/Latin1StringsProbe.java
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

import org.apache.tika.io.TikaInputStream;
import org.apache.tika.metadata.Metadata;
import org.apache.tika.parser.ParseContext;
import org.apache.tika.parser.strings.Latin1StringsParser;
import org.apache.tika.sax.ToXMLContentHandler;

public class Latin1StringsProbe {
    static final int BUF = 64 * 1024;

    static void piece(Random r, java.io.ByteArrayOutputStream b) {
        switch (r.nextInt(9)) {
            case 0, 1 -> { // printable ASCII run
                int n = r.nextInt(9);
                for (int i = 0; i < n; i++) b.write(0x20 + r.nextInt(0x5F));
            }
            case 2 -> b.write(new byte[]{(byte) 0xC3, (byte) (0x70 + r.nextInt(0x60))}, 0, 2);
            case 3 -> b.write(new byte[]{(byte) 0xC2, (byte) (0x90 + r.nextInt(0x40))}, 0, 2);
            case 4 -> b.write(0);
            case 5 -> { // UTF-16 ASCII
                int n = 1 + r.nextInt(6);
                boolean be = r.nextBoolean();
                for (int i = 0; i < n; i++) {
                    int c = 0x20 + r.nextInt(0x5F);
                    if (be) { b.write(0); b.write(c); } else { b.write(c); b.write(0); }
                }
            }
            case 6 -> b.write(r.nextInt(256));
            case 7 -> b.write(new int[]{9, 10, 13, 0x7F, 0xFF, 0xC0, 0xFE, 0x80}[r.nextInt(8)]);
            default -> b.write(0xC0 + r.nextInt(0x3F));
        }
    }

    static byte[] small(Random r) {
        java.io.ByteArrayOutputStream b = new java.io.ByteArrayOutputStream();
        int n = r.nextInt(40);
        for (int i = 0; i < n; i++) piece(r, b);
        return b.toByteArray();
    }

    static byte[] large(Random r, int edge) {
        byte[] a = new byte[BUF + 1 + r.nextInt(BUF)];
        for (int i = 0; i < a.length; i++) {
            a[i] = (byte) (r.nextInt(10) == 0 ? r.nextInt(256) : 'a' + r.nextInt(26));
        }
        switch (edge) {
            case 0 -> a[BUF - 1] = (byte) 0xC3;
            case 1 -> { a[BUF - 1] = (byte) 0xC2; a[BUF] = (byte) 0xA9; }
            case 2 -> { a[BUF - 2] = 0; a[BUF - 1] = 0; a[BUF] = 'x'; }
            case 3 -> a = Arrays.copyOf(a, BUF); // exactly one buffer
            case 4 -> { a = Arrays.copyOf(a, BUF); a[BUF - 1] = (byte) 0xC3; } // C3 at the end
            default -> { }
        }
        return a;
    }

    public static void main(String[] args) throws Exception {
        Random r = new Random(5);
        StringBuilder out = new StringBuilder();
        List<byte[]> inputs = new ArrayList<>();
        for (int i = 0; i < 3000; i++) inputs.add(small(r));
        for (int e = 0; e < 6; e++) inputs.add(large(r, e));
        for (byte[] in : inputs) {
            ToXMLContentHandler h = new ToXMLContentHandler();
            try (TikaInputStream tis = TikaInputStream.get(in)) {
                new Latin1StringsParser().parse(tis, h, new Metadata(), new ParseContext());
            }
            String xml = h.toString();
            int b0 = xml.indexOf("<body");
            out.append(HexFormat.of().formatHex(in)).append('\t')
               .append(xml.substring(b0).replace("\\", "\\\\").replace("\t", "\\t")
                       .replace("\n", "\\n").replace("\r", "\\r")).append('\n');
        }
        Files.writeString(
                Paths.get("crates/tika-parser-text/tests/fixtures/java_latin1_strings_probe.tsv"),
                out.toString(), StandardCharsets.UTF_8);
        System.out.println("wrote " + out.length() + " chars");
    }
}
