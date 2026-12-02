// SPDX-License-Identifier: Apache-2.0
//
// Prints MojibusterEncodingDetector.detect(bytes, metadata) on generated
// inputs, one tab-separated line each:
//   detect  content type ("-": no metadata; "magic:<type>|<header>": the
//           magic-detected type over a Content-Type header), input (hex),
//           then the results, space-separated, each
//           charset/label/confidence (Float.floatToIntBits hex)/result type
// Inputs: sample text in the charsets the model knows (whole, cut short,
// wrapped in HTML), BOMs, UTF-8 with stray errors, ISO-2022, controls, the
// unit tests' inputs, and random bytes.
// Output: crates/tika-encoding-detector-mojibuster/tests/fixtures/java_detector_probe.tsv
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/mojibuster/DetectorProbe.java
import java.io.ByteArrayOutputStream;
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.List;
import java.util.Random;

import org.apache.tika.detect.EncodingResult;
import org.apache.tika.metadata.HttpHeaders;
import org.apache.tika.metadata.Metadata;
import org.apache.tika.metadata.TikaCoreProperties;
import org.apache.tika.ml.chardetect.MojibusterEncodingDetector;

public class DetectorProbe {
    static MojibusterEncodingDetector det;

    static String hex(byte[] b) {
        StringBuilder sb = new StringBuilder();
        for (byte x : b) sb.append(String.format("%02X", x & 0xFF));
        return sb.toString();
    }

    static byte[] cat(byte[]... parts) {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        for (byte[] p : parts) o.writeBytes(p);
        return o.toByteArray();
    }

    static void detect(String ct, byte[] in) {
        Metadata m = null;
        if (ct != null) {
            m = new Metadata();
            if (ct.startsWith("magic:")) {
                String[] p = ct.substring(6).split("\\|");
                m.set(TikaCoreProperties.CONTENT_TYPE_MAGIC_DETECTED, p[0]);
                m.set(HttpHeaders.CONTENT_TYPE, p[1]);
            } else {
                m.set(HttpHeaders.CONTENT_TYPE, ct);
            }
        }
        List<EncodingResult> rs = det.detect(in, m);
        StringBuilder sb = new StringBuilder("detect\t").append(ct == null ? "-" : ct)
                .append('\t').append(hex(in)).append('\t');
        for (int i = 0; i < rs.size(); i++) {
            EncodingResult e = rs.get(i);
            if (i > 0) sb.append(' ');
            sb.append(e.getCharset().name()).append('/').append(e.getLabel()).append('/')
                    .append(String.format("%08X", Float.floatToIntBits(e.getConfidence())))
                    .append('/').append(e.getResultType());
        }
        System.out.println(sb);
    }

    static void detect(byte[] in) {
        detect(null, in);
    }

    static byte[] mixed(Random r, int n, int highPct, int ctlPct) {
        byte[] b = new byte[n];
        for (int i = 0; i < n; i++) {
            int k = r.nextInt(100);
            b[i] = k < highPct ? (byte) (0x80 + r.nextInt(0x80))
                    : k < highPct + ctlPct ? (byte) r.nextInt(0x20) : (byte) (0x20 + r.nextInt(0x5F));
        }
        return b;
    }

    public static void main(String[] args) throws Exception {
        System.out.println("# java.version=" + System.getProperty("java.version"));
        det = new MojibusterEncodingDetector();
        String[] samples = {
                "The café on the corner opens at nine; naïve façade, Grüße aus München. ",
                "Съешь же ещё этих мягких французских булок, да выпей чаю. ",
                "Η Ελλάδα είναι χώρα της νοτιοανατολικής Ευρώπης. Άρθρα. ",
                "مرحبا بالعالم هذا نص عربي عن الحاسوب والكتب في المدينة اليوم. ",
                "שלום עולם זהו מסמך בעברית על המחשב והספרים של המדינה היום. ",
                "日本語のテキストです。これは文字コード判定のテストです。 ",
                "中文文本的编码检测测试，没有字节顺序标记。這是第二句話。 ",
                "안녕하세요 이것은 진짜 한국어 문장입니다. ",
                "Doğu Türkçe metin şöyle: ığüşöç İĞÜŞÖÇ. ",
                "Žluťoučký kůň úpěl ďábelské ódy. Zażółć gęślą jaźń. ",
                "The Earth’s climate “greenhouse effect” isn’t a closed loop. ",
                "The cafe on the corner opens at nine, and only one word is café. ",
        };
        String[] charsets = {"UTF-8", "UTF-16LE", "UTF-16BE", "UTF-32LE", "UTF-32BE", "windows-1250",
                "windows-1251", "windows-1252", "windows-1253", "windows-1254", "windows-1255",
                "windows-1256", "windows-1257", "ISO-8859-1", "ISO-8859-2", "ISO-8859-5", "ISO-8859-7",
                "ISO-8859-8", "ISO-8859-15", "KOI8-R", "KOI8-U", "IBM866", "IBM850", "IBM852",
                "x-MacRoman", "x-MacCyrillic", "Shift_JIS", "EUC-JP", "EUC-KR", "GBK", "GB18030", "Big5",
                "IBM424", "IBM420", "IBM500", "x-windows-874", "ISO-2022-JP", "ISO-2022-KR",
                "x-ISO-2022-CN-GB"};
        for (String cs : charsets) {
            Charset c = Charset.forName(cs);
            for (String s : samples) {
                if (!c.newEncoder().canEncode(s.replace("’", "'").replace("“", "\"").replace("”", "\""))
                        && !c.newEncoder().canEncode(s)) {
                    // unmappable chars become '?': still a probe, only once
                    detect(s.getBytes(c));
                    continue;
                }
                byte[] full = s.repeat(3).getBytes(c);
                detect(full);
                for (int n : new int[]{2, 9, 16, 32, 64}) {
                    detect(Arrays.copyOf(full, Math.min(full.length, n)));
                }
                byte[] html = cat("<html><head><title>t</title></head><body><p>".getBytes(StandardCharsets.US_ASCII),
                        full, "</p></body></html>".getBytes(StandardCharsets.US_ASCII));
                detect(html);
                detect("text/html; charset=whatever", html);
                detect("text/plain", html);
                detect("magic:text/plain|text/html", html);
                detect("application/xhtml+xml", html);
            }
        }
        // BOMs
        byte[][] boms = {{(byte) 0xEF, (byte) 0xBB, (byte) 0xBF}, {(byte) 0xFF, (byte) 0xFE},
                {(byte) 0xFE, (byte) 0xFF}, {(byte) 0xFF, (byte) 0xFE, 0, 0}, {0, 0, (byte) 0xFE, (byte) 0xFF}};
        String[] bomCs = {"UTF-8", "UTF-16LE", "UTF-16BE", "UTF-32LE", "UTF-32BE"};
        for (int i = 0; i < boms.length; i++) {
            for (String s : new String[]{samples[0], samples[1], "Hello, world.", "x"}) {
                detect(cat(boms[i], s.getBytes(bomCs[i])));
            }
            detect(boms[i]);
        }
        // tiny and ASCII
        detect(new byte[0]);
        detect(new byte[]{'a'});
        detect(new byte[]{(byte) 0xE9});
        detect(new byte[]{(byte) 0xE9, (byte) 0xE9});
        detect("Hello world, this is ordinary 7-bit ASCII prose with no escapes.".getBytes(StandardCharsets.US_ASCII));
        String line = "This is a plain English sentence about nothing in particular.\r\n";
        for (int c : new int[]{0x01, 0x08, 0x0B, 0x0E, 0x1A, 0x7F}) {
            detect((line.repeat(3) + (char) c).getBytes(StandardCharsets.US_ASCII));
        }
        detect(cat("terminal log dump: ".getBytes(StandardCharsets.US_ASCII),
                new byte[]{0x1b, '$', 'B', 0x1b, '(', 'B'},
                "back to ascii output".getBytes(StandardCharsets.US_ASCII)));
        detect(("日本語のテスト文章です。これは ISO-2022-JP でエンコードされた純粋に7ビットの文書です。")
                .getBytes("ISO-2022-JP"));
        detect(("안녕하세요 이것은 ISO-2022-KR 로 인코딩된 한국어 문서입니다 순수한 7비트 텍스트입니다")
                .getBytes("ISO-2022-KR"));
        // UTF-8 with stray errors: the tolerance paths
        String bengali = "সেমিতে ক্রোয়েশিয়া টাইব্রেকারে রাশিয়াকে হারিয়ে ফাইনালে উঠেছে। ";
        for (int rep : new int[]{1, 2, 5, 30, 200}) {
            byte[] body = bengali.repeat(rep).getBytes(StandardCharsets.UTF_8);
            for (int errs : new int[]{1, 2, 3, 10}) {
                byte[] b = body.clone();
                for (int e = 0; e < errs; e++) b[(e * 7919 + 13) % b.length] = (byte) 0xA9;
                detect(b);
                detect(cat("<html><head><meta name=\"c\" content=\"".getBytes(StandardCharsets.US_ASCII),
                        new byte[]{(byte) 0xA9}, "\"></head><body>".getBytes(StandardCharsets.US_ASCII), b));
            }
            byte[] fffd = cat(body, "���".repeat(rep).getBytes(StandardCharsets.UTF_8));
            fffd[fffd.length / 2] = (byte) 0xC0;
            detect(fffd);
        }
        detect(cat(new byte[]{(byte) 0xA9}, "café-Köln.txt".getBytes(StandardCharsets.UTF_8)));
        detect("说明.txt".getBytes("GBK"));
        detect("Sauté.txt".getBytes("windows-1252"));
        for (String h : new String[]{"95b68fcd312e747874", "95b68fcd322e747874",
                "c9f3bcc6d1b9cbf5b0fccec4bcfebceccbf7b2e2cad42f"}) {
            byte[] b = new byte[h.length() / 2];
            for (int i = 0; i < b.length; i++) b[i] = (byte) Integer.parseInt(h.substring(2 * i, 2 * i + 2), 16);
            detect(b);
        }
        // entity-only markup
        detect(("caf&eacute; &amp; cr&egrave;me &lt;br&gt; na&iuml;ve " + "Grüße").getBytes("windows-1252"));
        // random
        Random r = new Random(20261202);
        for (int t = 0; t < 400; t++) {
            int n = 1 + r.nextInt(t % 10 == 0 ? 3000 : 200);
            detect(mixed(r, n, r.nextInt(100), r.nextInt(10)));
        }
        for (int t = 0; t < 100; t++) {
            byte[] b = new byte[2 + r.nextInt(600)];
            r.nextBytes(b);
            detect(b);
        }
    }
}
