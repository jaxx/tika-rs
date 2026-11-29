// SPDX-License-Identifier: Apache-2.0
//
// Prints how the JDK decodes byte strings (new String(bytes, charset), which
// replaces bad input with U+FFFD): one line per charset and input, the
// charset, the input in hex and the UTF-16 units of the result in hex:
// crates/tika-core/tests/fixtures/charset/jdk_decode.tsv.
//   docker run --rm -v <this dir>:/w -w /w eclipse-temurin:21-jdk java DecodeProbe.java
import java.nio.charset.Charset;

public class DecodeProbe {
    static final String[] CHARSETS = {
        "UTF-8", "UTF-16", "UTF-16BE", "UTF-16LE", "UTF-32", "UTF-32BE", "UTF-32LE",
        "US-ASCII", "ISO-8859-1", "windows-1252", "IBM500", "IBM420",
        "Shift_JIS", "windows-31j", "EUC-JP", "x-eucJP-Open", "EUC-KR", "x-windows-949",
        "GBK", "GB2312", "GB18030", "Big5", "Big5-HKSCS", "ISO-2022-JP", "x-windows-50221",
    };
    static final String[] INPUTS = {
        "", "41", "80", "FF", "C3A9", "C3", "C341", "E282", "E282AC", "E28241", "EDA080",
        "EDBFBF", "F4908080", "C0AF", "E080AF", "F09F9880", "F09F98", "E228A1", "EFBBBF41",
        "F888808080", "FEFF0041", "FFFE4100", "0041", "4100", "D8000041", "0041D800", "DC00",
        "D83DDE00", "00", "004100", "FFFE", "0000FEFF00000041", "FFFE000041000000",
        "00110000", "0000D800", "000000", "00000041", "8740", "82A0", "82", "8220", "ADA1",
        "A4A2", "B0A1", "8FA2AF", "8FA2", "A1C1", "81308130", "8130", "A3E1", "8840", "8862",
        "1B24423B7A1B2842", "1B24422D211B2842", "A1", "A1A1", "C8A1", "81FF", "FE41",
    };

    public static void main(String[] args) {
        System.out.println("# java.version=" + System.getProperty("java.version"));
        for (String name : CHARSETS) {
            Charset cs = Charset.forName(name);
            for (String hex : INPUTS) {
                byte[] b = new byte[hex.length() / 2];
                for (int i = 0; i < b.length; i++) {
                    b[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
                }
                String s = new String(b, cs);
                StringBuilder out = new StringBuilder();
                for (int i = 0; i < s.length(); i++) {
                    out.append(String.format("%04X", (int) s.charAt(i)));
                }
                System.out.println(name + "\t" + hex + "\t" + out);
            }
        }
    }
}
