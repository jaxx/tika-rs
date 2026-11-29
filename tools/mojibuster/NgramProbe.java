// SPDX-License-Identifier: Apache-2.0
//
// Prints what Mojibuster's n-gram model and its helpers give on generated
// inputs, one tab-separated line each (inputs in hex):
//   ngram   input, logits (Float.floatToIntBits hex, comma-separated) or
//           "abstain", then HashedNgramEncodingDetector.detect: charset/label/
//           confidence bits per result, space-separated ("-" if none)
//   wide    input, WideUnicodeDetector.analyze: charset or "-", then
//           invalidUtf16Be, invalidUtf16Le, invalidUtf32Be, invalidUtf32Le
//   table   charset, DecodeEquivalence.tableFor as 256 x 4 hex digits, or "null"
// Output: crates/tika-encoding-detector-mojibuster/tests/fixtures/java_ngram_probe.tsv
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/mojibuster/NgramProbe.java
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Random;

import org.apache.tika.detect.EncodingResult;
import org.apache.tika.ml.chardetect.HashedNgramEncodingDetector;
import org.apache.tika.ml.chardetect.HashedNgramModel;

public class NgramProbe {
    static String hex(byte[] b) {
        StringBuilder sb = new StringBuilder();
        for (byte x : b) sb.append(String.format("%02X", x & 0xFF));
        return sb.toString();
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

    static HashedNgramModel model;
    static HashedNgramEncodingDetector detector;
    static Method analyze;
    static Method tableFor;

    static void ngram(byte[] in) {
        float[] out = new float[model.getNumClasses()];
        StringBuilder sb = new StringBuilder("ngram\t").append(hex(in)).append('\t');
        if (model.logits(in, 0, in.length, out)) {
            for (int c = 0; c < out.length; c++) {
                if (c > 0) sb.append(',');
                sb.append(String.format("%08X", Float.floatToIntBits(out[c])));
            }
        } else {
            sb.append("abstain");
        }
        sb.append('\t');
        List<EncodingResult> rs = detector.detect(in);
        if (rs.isEmpty()) sb.append('-');
        for (int i = 0; i < rs.size(); i++) {
            EncodingResult e = rs.get(i);
            if (i > 0) sb.append(' ');
            sb.append(e.getCharset().name()).append('/').append(e.getLabel()).append('/')
                    .append(String.format("%08X", Float.floatToIntBits(e.getConfidence())));
        }
        System.out.println(sb);
    }

    static void wide(byte[] in) throws Exception {
        Object r = analyze.invoke(null, (Object) in);
        StringBuilder sb = new StringBuilder("wide\t").append(hex(in)).append('\t');
        Charset cs = (Charset) field(r, "charset");
        sb.append(cs == null ? "-" : cs.name());
        for (String f : new String[]{"invalidUtf16Be", "invalidUtf16Le", "invalidUtf32Be", "invalidUtf32Le"}) {
            sb.append('\t').append((Boolean) field(r, f) ? 1 : 0);
        }
        System.out.println(sb);
    }

    static Object field(Object o, String name) throws Exception {
        Field f = o.getClass().getDeclaredField(name);
        f.setAccessible(true);
        return f.get(o);
    }

    public static void main(String[] args) throws Exception {
        System.out.println("# java.version=" + System.getProperty("java.version"));
        model = HashedNgramEncodingDetector.loadDefaultModel();
        detector = new HashedNgramEncodingDetector(model);
        Class<?> w = Class.forName("org.apache.tika.ml.chardetect.WideUnicodeDetector");
        analyze = w.getDeclaredMethod("analyze", byte[].class);
        analyze.setAccessible(true);
        tableFor = Class.forName("org.apache.tika.ml.chardetect.DecodeEquivalence")
                .getDeclaredMethod("tableFor", Charset.class);
        tableFor.setAccessible(true);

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
        };
        String[] charsets = {"UTF-8", "UTF-16LE", "UTF-16BE", "UTF-32LE", "UTF-32BE", "windows-1250",
                "windows-1251", "windows-1252", "windows-1253", "windows-1254", "windows-1255",
                "windows-1256", "windows-1257", "ISO-8859-2", "ISO-8859-5", "ISO-8859-7", "ISO-8859-8",
                "KOI8-R", "KOI8-U", "IBM866", "IBM850", "IBM852", "x-MacRoman", "x-MacCyrillic",
                "Shift_JIS", "EUC-JP", "EUC-KR", "GBK", "GB18030", "Big5", "IBM424", "IBM420", "IBM500",
                "x-windows-874", "ISO-2022-JP"};
        for (String cs : charsets) {
            Charset c = Charset.forName(cs);
            for (String s : samples) {
                byte[] full = s.repeat(3).getBytes(c);
                ngram(full);
                ngram(java.util.Arrays.copyOf(full, Math.min(full.length, 24)));
                wide(full);
            }
        }
        Random r = new Random(20261129);
        for (int t = 0; t < 300; t++) {
            int n = 1 + r.nextInt(t % 10 == 0 ? 3000 : 200);
            ngram(mixed(r, n, r.nextInt(100), r.nextInt(10)));
        }
        for (int t = 0; t < 200; t++) {
            byte[] b = new byte[8 + r.nextInt(80)];
            r.nextBytes(b);
            int mode = r.nextInt(4);
            for (int i = 0; i < b.length; i++) {
                if (mode == 1 && i % 2 == 0) b[i] = 0;
                if (mode == 2 && i % 4 != 0) b[i] = 0;
                if (mode == 3 && r.nextInt(3) == 0) b[i] = (byte) (0xD8 + r.nextInt(8));
            }
            wide(b);
        }
        // long probes: past the early-stop checkpoint
        ngram("Новая программа по профилактике насилия и жестокого обращения с детьми. ".repeat(80)
                .concat("Ёлка № 5. ").getBytes(Charset.forName("windows-1251")));
        ngram("日本語のテキストです。これは文字コード判定のテストで、長い文書を想定しています。".repeat(90)
                .getBytes(Charset.forName("Shift_JIS")));
        ngram("Η πρόληψη της βίας και της κακοποίησης των παιδιών είναι σημαντική. ".repeat(80)
                .concat("Άρθρα για την πρόληψη. ").getBytes(Charset.forName("windows-1253")));
        ngram("Grüße aus München, schöne Grüße und viele Wörter über Straßen. ".repeat(400)
                .getBytes(Charset.forName("windows-1252")));

        for (Charset c : Charset.availableCharsets().values()) {
            char[] t;
            try {
                t = (char[]) tableFor.invoke(null, c);
            } catch (Exception e) {
                t = null;
            }
            StringBuilder sb = new StringBuilder("table\t").append(c.name()).append('\t');
            if (t == null) {
                sb.append("null");
            } else {
                for (char x : t) sb.append(String.format("%04X", (int) x));
            }
            System.out.println(sb);
        }
    }
}
