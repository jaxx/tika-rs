// SPDX-License-Identifier: Apache-2.0
//
// Prints what tika-encoding-detector-mojibuster's byte-level classes give on
// generated inputs, one tab-separated line each (inputs in hex):
//   strip     input, tags+entities output, tagCount, entityCount, tags-only output, tagCount
//   rules     input, ascii, iso2022, hz, ebcdicLikely, ibm424, ibm500, crlf, c1, gb18030,
//             utf8 errors, sequences, truncatedTailInvalid, result, wide
//   cjk       charset, input, strippedFailureRate
//   letters   charset, one 0/1 per byte 0x80-0xFF (HighByteLetterStats cased letter)
//   evidence  EvidenceProbeTest input name, SHA-256 of the input, of the prefix
//             (AdaptiveProbe) and of the evidence probe
// Output: crates/tika-encoding-detector-mojibuster/tests/fixtures/java_probe.tsv
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/mojibuster/MojibusterProbe.java
import java.io.ByteArrayOutputStream;
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Random;
import java.util.function.Function;

import org.apache.tika.detect.HighByteLetterStats;
import org.apache.tika.io.TikaInputStream;
import org.apache.tika.ml.chardetect.AdaptiveProbe;
import org.apache.tika.ml.chardetect.CjkDecodeValidator;
import org.apache.tika.ml.chardetect.EvidenceProbe;
import org.apache.tika.ml.chardetect.HtmlByteStripper;
import org.apache.tika.ml.chardetect.StructuralEncodingRules;

public class MojibusterProbe {
    static String hex(byte[] b, int off, int len) {
        StringBuilder sb = new StringBuilder();
        for (int i = off; i < off + len; i++) sb.append(String.format("%02X", b[i] & 0xFF));
        return sb.toString();
    }

    static String hex(byte[] b) {
        return hex(b, 0, b.length);
    }

    static String sha(byte[] b) throws Exception {
        return hex(MessageDigest.getInstance("SHA-256").digest(b));
    }

    static final byte[] MARKUP = "<>!-/?&;#x\"'= \t\nscriptyleSCRIPTaltitle0123456789abcdefAF".getBytes(StandardCharsets.US_ASCII);

    static byte[] markup(Random r, int n) {
        byte[] b = new byte[n];
        for (int i = 0; i < n; i++) {
            int k = r.nextInt(10);
            b[i] = k < 7 ? MARKUP[r.nextInt(MARKUP.length)] : k < 9 ? (byte) (0x20 + r.nextInt(0x5F)) : (byte) (0x80 + r.nextInt(0x80));
        }
        return b;
    }

    static byte[] mixed(Random r, int n, int highPct) {
        byte[] b = new byte[n];
        for (int i = 0; i < n; i++) {
            b[i] = r.nextInt(100) < highPct ? (byte) (0x80 + r.nextInt(0x80)) : (byte) r.nextInt(0x80);
        }
        return b;
    }

    static int b(boolean x) {
        return x ? 1 : 0;
    }

    static void rules(byte[] in) {
        Charset iso = StructuralEncodingRules.detectIso2022(in);
        StructuralEncodingRules.Utf8Stats s = StructuralEncodingRules.utf8Stats(in);
        System.out.println("rules\t" + hex(in) + "\t" + b(StructuralEncodingRules.checkAscii(in))
                + "\t" + (iso == null ? "-" : iso.name()) + "\t" + b(StructuralEncodingRules.checkHz(in))
                + "\t" + b(StructuralEncodingRules.isEbcdicLikely(in)) + "\t" + b(StructuralEncodingRules.checkIbm424(in))
                + "\t" + b(StructuralEncodingRules.checkIbm500(in)) + "\t" + b(StructuralEncodingRules.hasCrlfBytes(in))
                + "\t" + b(StructuralEncodingRules.hasC1Bytes(in)) + "\t" + b(StructuralEncodingRules.hasGb18030FourByteSequence(in))
                + "\t" + s.errors() + "\t" + s.sequences() + "\t" + b(s.truncatedTailInvalid()) + "\t" + s.toResult()
                + "\t" + b(StructuralEncodingRules.hasWideUtf8Sequence(in)));
    }

    // EvidenceProbeTest's input builders
    static byte[] ascii(int n, long seed) {
        String[] words = {"Received:", "from", "mail", "server", "by", "relay", "with", "ESMTP",
                "id", "for", "Tue,", "Nov", "2026", "Subject:", "report", "status", "the", "and"};
        Random r = new Random(seed);
        StringBuilder sb = new StringBuilder();
        while (sb.length() < n) {
            sb.append(words[r.nextInt(words.length)]).append(r.nextInt(8) == 0 ? "\r\n" : " ");
        }
        return sb.substring(0, n).getBytes(StandardCharsets.US_ASCII);
    }

    static byte[] cat(byte[]... parts) {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        for (byte[] p : parts) o.writeBytes(p);
        return o.toByteArray();
    }

    static void evidence(String name, byte[] in) throws Exception {
        int ct = AdaptiveProbe.DEFAULT_CONTENT_TARGET, rc = AdaptiveProbe.DEFAULT_RAW_CAP;
        byte[] pre, ev;
        try (TikaInputStream tis = TikaInputStream.get(in)) {
            pre = AdaptiveProbe.read(tis, ct, rc);
        }
        try (TikaInputStream tis = TikaInputStream.get(in)) {
            ev = EvidenceProbe.read(tis, ct, rc);
        }
        System.out.println("evidence\t" + name + "\t" + sha(in) + "\t" + sha(pre) + "\t" + sha(ev));
    }

    static final String RUSSIAN = "Съешь же ещё этих мягких французских булок, да выпей чаю. ";
    static final String JAPANESE = "日本語のテスト文章です。これは七ビットの文書です。";
    static final String HEBREW = "שלום עולם זהו מסמך בעברית על המחשב והספרים של המדינה היום. ";
    static final String ARABIC = "مرحبا بالعالم هذا نص عربي عن الحاسوب والكتب في المدينة اليوم. ";
    static final String LATIN = "\nPage 12 of 345 - Report ABC 2024 - Ref 9876\n";

    public static void main(String[] args) throws Exception {
        System.out.println("# java.version=" + System.getProperty("java.version"));
        Random r = new Random(20261129);
        for (int t = 0; t < 400; t++) {
            byte[] in = markup(r, 1 + r.nextInt(120));
            byte[] d1 = new byte[in.length], d2 = new byte[in.length];
            HtmlByteStripper.Result a = HtmlByteStripper.stripTagsAndEntities(in, 0, in.length, d1, 0);
            HtmlByteStripper.Result c = HtmlByteStripper.stripTags(in, 0, in.length, d2, 0);
            System.out.println("strip\t" + hex(in) + "\t" + hex(d1, 0, a.length) + "\t" + a.tagCount
                    + "\t" + a.entityCount + "\t" + hex(d2, 0, c.length) + "\t" + c.tagCount);
        }
        String[] texts = {"plain", "héllo wörld 中文 😀", "\r\nline", "~{abc~}", "\u001b$B8@\u001b(B",
                "\u001b$)C", "\u001b$)A", "\u001b$*H", "\u001b$", "\u001b$)"};
        for (String s : texts) rules(s.getBytes(StandardCharsets.UTF_8));
        for (String cs : new String[]{"IBM424", "IBM500", "IBM420", "IBM037", "Shift_JIS", "GB18030"}) {
            Charset c = Charset.forName(cs);
            rules((HEBREW + "Hello World 2024 " + ARABIC + "日本語").getBytes(c));
            rules(("Hello world, this is plain text. " + RUSSIAN).getBytes(c));
        }
        for (int t = 0; t < 400; t++) {
            int n = r.nextInt(5) == 0 ? 8 + r.nextInt(30) : 1 + r.nextInt(300);
            byte[] in = mixed(r, n, r.nextInt(100));
            if (r.nextInt(4) == 0) {
                for (int i = 0; i < in.length; i++) {
                    int k = r.nextInt(10);
                    if (k < 3) in[i] = 0x40;
                    else if (k < 4) in[i] = 0x20;
                }
            }
            rules(in);
        }
        String[] cjk = {"Shift_JIS", "windows-31j", "EUC-JP", "EUC-KR", "x-windows-949", "GBK",
                "GB2312", "GB18030", "Big5", "Big5-HKSCS"};
        String[] samples = {"日本語のテスト文章をたくさん書いて高バイトを十分に確保しますこれは本物の日本語です",
                "안녕하세요 이것은 진짜 한국어 문장입니다 고바이트를 충분히 확보하기 위해 여러 글자를 적습니다",
                "中文测试文本这是一个用于检测的中文句子我们需要足够多的高字节内容",
                "繁體中文測試文字這是一個用於檢測的句子我們需要足夠多的高位元組內容",
                "Ovo je čist UTF-8 tekst s hrvatskim slovima čćžšđ ČĆŽŠĐ šššššššššš čččččččččč đđđđđđđđđđ"};
        for (String cs : cjk) {
            Charset c = Charset.forName(cs);
            for (String s : samples) {
                for (Charset enc : new Charset[]{c, StandardCharsets.UTF_8, Charset.forName("windows-1252")}) {
                    byte[] in = cat(s.getBytes(enc), "mixed ".getBytes(StandardCharsets.US_ASCII), s.getBytes(c));
                    System.out.println("cjk\t" + cs + "\t" + hex(in) + "\t" + CjkDecodeValidator.strippedFailureRate(in, c));
                }
            }
            for (int t = 0; t < 40; t++) {
                byte[] in = mixed(r, 30 + r.nextInt(200), 30 + r.nextInt(70));
                System.out.println("cjk\t" + cs + "\t" + hex(in) + "\t" + CjkDecodeValidator.strippedFailureRate(in, c));
            }
        }
        for (String cs : new String[]{"windows-1250", "windows-1251", "windows-1252", "windows-1253",
                "windows-1254", "windows-1255", "windows-1256", "windows-1257", "windows-1258",
                "ISO-8859-1", "ISO-8859-2", "ISO-8859-5", "ISO-8859-7", "ISO-8859-15", "KOI8-R",
                "KOI8-U", "IBM437", "IBM850", "IBM852", "IBM855", "IBM866", "x-MacRoman",
                "x-MacCyrillic", "IBM500", "IBM424", "IBM420", "windows-874", "TIS-620"}) {
            StringBuilder sb = new StringBuilder();
            for (int x = 0x80; x <= 0xFF; x++) {
                sb.append(HighByteLetterStats.countCasedHighByteLetters(new byte[]{(byte) x}, Charset.forName(cs)));
            }
            System.out.println("letters\t" + cs + "\t" + sb);
        }
        Charset w1252 = Charset.forName("windows-1252");
        evidence("lateUtf8", cat(ascii(40_000, 1), RUSSIAN.repeat(20).getBytes(StandardCharsets.UTF_8), ascii(5_000, 2)));
        evidence("afterNewline", cat("café ".getBytes(w1252), ascii(40_000, 3), RUSSIAN.repeat(20).getBytes(StandardCharsets.UTF_8)));
        evidence("decisive", cat(RUSSIAN.repeat(5).getBytes(StandardCharsets.UTF_8), ascii(40_000, 4), "naïve".getBytes(w1252)));
        for (int n : new int[]{1, 7, 8}) {
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            o.writeBytes(ascii(40_000, 5));
            for (int i = 0; i < n; i++) {
                o.writeBytes(("Norrgård " + new String(ascii(400, i), StandardCharsets.US_ASCII)).getBytes(w1252));
            }
            evidence("sparse" + n, o.toByteArray());
        }
        Charset sjis = Charset.forName("windows-31j");
        for (int split = 0; split < 4; split++) {
            String chars = "表ソ能予あい日本";
            Random rr = new Random(split);
            StringBuilder sb = new StringBuilder();
            while (sb.length() < 600) {
                for (int i = 0, k = 1 + rr.nextInt(6); i < k; i++) {
                    sb.append(chars.charAt(rr.nextInt(chars.length())));
                    if (rr.nextInt(3) == 0) sb.append('a');
                }
                sb.append(rr.nextInt(4) == 0 ? " ".repeat(40) : "  ");
            }
            evidence("dbcs" + split, cat(ascii(AdaptiveProbe.DEFAULT_CONTENT_TARGET - split, 6), sb.toString().getBytes(sjis)));
        }
        byte[] jp = ("Dear user, " + JAPANESE.repeat(10) + " thanks.\n").getBytes("ISO-2022-JP");
        evidence("iso2022jp", cat(ascii(20_000, 7), jp, ascii(5_000, 8)));
        byte[] jp2 = JAPANESE.repeat(10).getBytes("ISO-2022-JP");
        evidence("iso2022late", cat(ascii(20_000, 9), jp2, ascii(5_000, 10), "café".getBytes(w1252)));
        evidence("iso2022early", cat(jp2, ascii(20_000, 11), "café".getBytes(w1252)));
        byte[] gb = "中文测试文本".repeat(40).getBytes("GB2312");
        ByteArrayOutputStream hz = new ByteArrayOutputStream();
        hz.writeBytes("~{".getBytes(StandardCharsets.US_ASCII));
        for (byte x : gb) hz.write(x & 0x7F);
        hz.writeBytes("~}".getBytes(StandardCharsets.US_ASCII));
        byte[] hzb = cat(ascii(20_000, 12), hz.toByteArray(), ascii(5_000, 13));
        evidence("hz", hzb);
        evidence("hzStray", cat(hzb, "café".getBytes(w1252)));
        byte[] u7 = cat(ascii(20_000, 14), "+BB8EQAQ4BDIENQRC-".getBytes(StandardCharsets.US_ASCII), ascii(5_000, 15));
        evidence("utf7", u7);
        evidence("utf7Stray", cat(u7, "café".getBytes(w1252)));
        for (int shift = 0; shift < 10; shift++) {
            byte[] hzs = "~{<:WS~}".getBytes(StandardCharsets.US_ASCII);
            byte[] fake = "a+b c~d ~~ +0100 ".getBytes(StandardCharsets.US_ASCII);
            byte[] latin = "éèêëàâçô".getBytes(w1252);
            evidence("alignHz" + shift, cat(ascii(30_000 + shift, 19), fake, ascii(3_000, 20), hzs, ascii(3_000, 21)));
            evidence("alignHigh" + shift, cat(ascii(30_000 + shift, 22), fake, ascii(3_000, 23), latin, ascii(3_000, 24)));
        }
        ByteArrayOutputStream sigs = new ByteArrayOutputStream();
        sigs.writeBytes(ascii(20_000, 18));
        for (int i = 0; i < 3_000; i++) {
            sigs.writeBytes(("~{" + "ab".repeat(15) + "~}").getBytes(StandardCharsets.US_ASCII));
            sigs.writeBytes(ascii(100, i));
        }
        evidence("sigBudget", sigs.toByteArray());
        Charset ibm424 = Charset.forName("IBM424");
        evidence("ibm424", cat(HEBREW.repeat(300).getBytes(ibm424), LATIN.repeat(3).getBytes(ibm424)));
        Charset ibm420 = Charset.forName("IBM420");
        evidence("ibm420", cat(ARABIC.repeat(300).getBytes(ibm420), LATIN.repeat(3).getBytes(ibm420)));
        evidence("probeCached", cat(ascii(40_000, 17), RUSSIAN.repeat(20).getBytes(StandardCharsets.UTF_8)));
    }
}
