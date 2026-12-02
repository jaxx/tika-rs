// SPDX-License-Identifier: Apache-2.0
//
// Prints the JDK's ISO-2022-KR and ISO-2022-CN decodes (new String(bytes,
// charset): malformed input becomes U+FFFD), one tab-separated line each:
//   decode  charset, input (hex), the decoded UTF-16 units (hex, 4 digits each)
// Inputs: real text encoded by the JDK (ISO-2022-KR, x-ISO-2022-CN-GB,
// x-ISO-2022-CN-CNS), and random sequences of escapes, shifts and bytes.
// Output: crates/tika-core/tests/fixtures/java_iso2022_decode.tsv
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     tools/mojibuster/Iso2022Probe.java
import java.io.ByteArrayOutputStream;
import java.nio.charset.Charset;
import java.util.Random;

public class Iso2022Probe {
    static String hex(byte[] b) {
        StringBuilder sb = new StringBuilder();
        for (byte x : b) sb.append(String.format("%02X", x & 0xFF));
        return sb.toString();
    }

    static byte[] unhex(String s) {
        byte[] b = new byte[s.length() / 2];
        for (int i = 0; i < b.length; i++) b[i] = (byte) Integer.parseInt(s.substring(2 * i, 2 * i + 2), 16);
        return b;
    }

    static void decode(String cs, byte[] in) {
        String s = new String(in, Charset.forName(cs));
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < s.length(); i++) sb.append(String.format("%04X", (int) s.charAt(i)));
        System.out.println("decode\t" + cs + "\t" + hex(in) + "\t" + sb);
    }

    static final byte[][] TOKENS = {
            {0x1B, '$', ')', 'C'}, {0x1B, '$', ')', 'A'}, {0x1B, '$', ')', 'G'}, {0x1B, '$', '*', 'H'},
            {0x1B, '$', '+', 'I'}, {0x1B, '$', 'A'}, {0x1B, '$', 'B'}, {0x1B, 'N'}, {0x1B, 'O'},
            {0x0E}, {0x0F}, {0x1B}, {0x1B, '$'}, {0x1B, '$', ')'}, {'\n'}, {'\r', '\n'}, {0x00},
            {(byte) 0xA4}, {0x7F}, {0x20},
    };

    public static void main(String[] args) throws Exception {
        System.out.println("# java.version=" + System.getProperty("java.version"));
        String[] korean = {"안녕하세요 이것은 ISO-2022-KR 로 인코딩된 한국어 문서입니다 순수한 7비트 텍스트입니다",
                "대한민국은 동아시아의 한반도 남부에 위치한 민주공화국이다.\r\n둘째 줄입니다.", "가", "Hello 世界 한글"};
        for (String s : korean) decode("ISO-2022-KR", s.getBytes("ISO-2022-KR"));
        String[] chinese = {"中文测试文本这是一个用于检测的中文句子", "繁體中文測試文字這是一個用於檢測的句子",
                "Hello 世界 中文\r\n第二行", "臺灣 香港 澳門 堃 犇"};
        for (String s : chinese) {
            for (String enc : new String[]{"x-ISO-2022-CN-GB", "x-ISO-2022-CN-CNS"}) {
                byte[] b = s.getBytes(enc);
                decode("ISO-2022-CN", b);
                decode("ISO-2022-KR", b);
            }
        }
        // after a bad escape: is SO's CNS plane 1 designation (or SS3's
        // plane) kept? The pair 49 49 is U+7F2E in GB2312, U+541B in CNS 1.
        String[] cnTails = {"1B24295A", "1B242A41", "1B242B41", "1B2458", "1B25", "1B4E7E7E", "1B4F7E7E", ""};
        for (String tail : cnTails) decode("ISO-2022-CN", unhex("1B2429470E4949" + tail + "4949"));
        for (String tail : cnTails) decode("ISO-2022-CN", unhex("1B242B4A1B4F4949" + tail + "1B4F4949"));
        Random r = new Random(20261129);
        for (int t = 0; t < 600; t++) {
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            int n = 1 + r.nextInt(25);
            for (int i = 0; i < n; i++) {
                if (r.nextInt(3) == 0) {
                    o.writeBytes(TOKENS[r.nextInt(TOKENS.length)]);
                } else {
                    for (int k = 0, m = 1 + r.nextInt(4); k < m; k++) o.write(0x21 + r.nextInt(0x5E));
                }
            }
            decode(t % 2 == 0 ? "ISO-2022-KR" : "ISO-2022-CN", o.toByteArray());
        }
    }
}
