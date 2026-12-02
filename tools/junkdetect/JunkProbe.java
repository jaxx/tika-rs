// SPDX-License-Identifier: Apache-2.0
//
// Runs tika-ml-junkdetect on the inputs of Mojibuster's detector probe
// (crates/tika-encoding-detector-mojibuster/tests/fixtures/java_detector_probe.tsv),
// one tab-separated line each:
//   chain  content type (as there), input (hex), the results of BOMDetector,
//          MetadataCharsetDetector, Mojibuster and the junk filter in a
//          CompositeEncodingDetector (charset/label/confidence bits/type,
//          space-separated), then the metadata it set (name=value, sorted, ";")
//   score  input line number (0-based among chain lines), charset: the
//          cleaned decode's SHA-256 (first 16 hex of its UTF-8), then the
//          bundled model's logit, windowMin, windowFracBelow0, coverage
//          (Double.doubleToLongBits hex), dominant script, pairValue bits
//   pair   line, charset A, charset B: pairwiseLogit bits, pairwiseDifference
// Output: crates/tika-ml-junkdetect/tests/fixtures/java_junk_probe.tsv
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/junkdetect/JunkProbe.java
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

import org.apache.tika.detect.BOMDetector;
import org.apache.tika.detect.CompositeEncodingDetector;
import org.apache.tika.detect.EncodingDetector;
import org.apache.tika.detect.EncodingResult;
import org.apache.tika.detect.MetadataCharsetDetector;
import org.apache.tika.io.TikaInputStream;
import org.apache.tika.metadata.HttpHeaders;
import org.apache.tika.metadata.Metadata;
import org.apache.tika.metadata.TikaCoreProperties;
import org.apache.tika.ml.chardetect.MojibusterEncodingDetector;
import org.apache.tika.ml.junkdetect.HashedJunkModel;
import org.apache.tika.ml.junkdetect.HtmlContentCleaner;
import org.apache.tika.ml.junkdetect.JunkDetector;
import org.apache.tika.ml.junkdetect.JunkFilterEncodingDetector;
import org.apache.tika.parser.ParseContext;

public class JunkProbe {
    /** The third decode of each input rotates through these. */
    static final String[] OTHERS = {"windows-1251", "GB18030", "Shift_JIS", "x-windows-949", "Big5",
            "ISO-8859-7", "UTF-16LE", "EUC-JP", "KOI8-R", "windows-1256", "x-MacRoman", "ISO-8859-2"};

    static String hex(byte[] b) {
        StringBuilder sb = new StringBuilder();
        for (byte x : b) sb.append(String.format("%02X", x & 0xFF));
        return sb.toString();
    }

    static byte[] unhex(String h) {
        byte[] b = new byte[h.length() / 2];
        for (int i = 0; i < b.length; i++) b[i] = (byte) Integer.parseInt(h.substring(2 * i, 2 * i + 2), 16);
        return b;
    }

    static String bits(double d) {
        return Long.toHexString(Double.doubleToLongBits(d));
    }

    public static void main(String[] args) throws Exception {
        HashedJunkModel model = JunkDetector.loadFromClasspath().getModel();
        EncodingDetector chain = new CompositeEncodingDetector(List.of(new BOMDetector(),
                new MetadataCharsetDetector(), new MojibusterEncodingDetector(),
                new JunkFilterEncodingDetector(model)));
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        StringBuilder out = new StringBuilder("# java.version=" + System.getProperty("java.version") + "\n");
        int line = 0;
        for (String l : Files.readAllLines(
                Path.of("crates/tika-encoding-detector-mojibuster/tests/fixtures/java_detector_probe.tsv"))) {
            if (!l.startsWith("detect\t")) continue;
            String[] f = l.split("\t", -1);
            String ct = f[1];
            byte[] in = unhex(f[2]);
            Metadata m = new Metadata();
            if (ct.startsWith("magic:")) {
                String[] p = ct.substring(6).split("\\|");
                m.set(TikaCoreProperties.CONTENT_TYPE_MAGIC_DETECTED, p[0]);
                m.set(HttpHeaders.CONTENT_TYPE, p[1]);
            } else if (!ct.equals("-")) {
                m.set(HttpHeaders.CONTENT_TYPE, ct);
            }
            List<EncodingResult> rs;
            try (TikaInputStream tis = TikaInputStream.get(in)) {
                rs = chain.detect(tis, m, new ParseContext());
            }
            StringBuilder sb = new StringBuilder("chain\t").append(ct).append('\t').append(f[2]).append('\t');
            for (int i = 0; i < rs.size(); i++) {
                EncodingResult e = rs.get(i);
                if (i > 0) sb.append(' ');
                sb.append(e.getCharset().name()).append('/').append(e.getLabel()).append('/')
                        .append(Integer.toHexString(Float.floatToIntBits(e.getConfidence()))).append('/')
                        .append(e.getResultType());
            }
            sb.append('\t');
            String[] names = m.names();
            Arrays.sort(names);
            for (int i = 0; i < names.length; i++) {
                if (i > 0) sb.append(';');
                sb.append(names[i]).append('=').append(String.join("|", m.getValues(names[i])));
            }
            out.append(sb).append('\n');

            String[] css = {"UTF-8", "windows-1252", OTHERS[line % OTHERS.length]};
            List<String> texts = new ArrayList<>();
            for (String cs : css) {
                String t = HtmlContentCleaner.clean(new String(in, Charset.forName(cs)));
                texts.add(t);
                HashedJunkModel.Score s = model.score(t);
                byte[] d = sha.digest(t.getBytes(StandardCharsets.UTF_8));
                out.append("score\t").append(line).append('\t').append(cs).append('\t')
                        .append(hex(d).substring(0, 16)).append('\t')
                        .append(bits(s.getLogit())).append('\t').append(bits(s.getWindowMin())).append('\t')
                        .append(bits(s.getWindowFracBelow0())).append('\t').append(bits(s.getCoverage()))
                        .append('\t').append(s.getDominantScript() == null ? "-" : s.getDominantScript().name())
                        .append('\t').append(bits(model.pairValue(t))).append('\n');
            }
            for (int j = 1; j < 3; j++) {
                out.append("pair\t").append(line).append('\t').append(css[0]).append('\t').append(css[j])
                        .append('\t').append(bits(model.pairwiseLogit(texts.get(0), texts.get(j))))
                        .append('\t').append(model.pairwiseDifference(texts.get(0), texts.get(j))).append('\n');
            }
            line++;
        }
        Files.writeString(Path.of("crates/tika-ml-junkdetect/tests/fixtures/java_junk_probe.tsv"), out);
        System.out.println(line + " inputs");
    }
}
