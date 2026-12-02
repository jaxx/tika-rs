// SPDX-License-Identifier: Apache-2.0
//
// Prints the JDK's 94x94 double-byte sets behind ISO-2022-KR and
// ISO-2022-CN, one line each: a name, then for each row 0x21-0x7E and
// column 0x21-0x7E the code point (hex) the pair decodes to, or "-" when it
// is unmapped. The pairs are decoded through the EUC form the JDK's ISO-2022
// decoders use: KSC5601 as EUC-KR, GB2312 as EUC-CN, CNS 11643 plane 1 as
// x-EUC-TW, planes 2-3 as x-EUC-TW with the SS2 prefix 8E A2-A3 (the JDK's
// ISO-2022-CN designates no other plane).
// Output: crates/tika-core/src/java/nio/iso2022_tables.txt
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     tools/charsets/Iso2022Tables.java
import java.nio.ByteBuffer;
import java.nio.CharBuffer;
import java.nio.charset.Charset;
import java.nio.charset.CharsetDecoder;
import java.nio.charset.CodingErrorAction;

public class Iso2022Tables {
    static void table(String name, String charset, byte[] prefix) throws Exception {
        CharsetDecoder d = Charset.forName(charset).newDecoder()
                .onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT);
        StringBuilder sb = new StringBuilder(name);
        for (int b1 = 0x21; b1 <= 0x7E; b1++) {
            for (int b2 = 0x21; b2 <= 0x7E; b2++) {
                byte[] in = new byte[prefix.length + 2];
                System.arraycopy(prefix, 0, in, 0, prefix.length);
                in[prefix.length] = (byte) (b1 | 0x80);
                in[prefix.length + 1] = (byte) (b2 | 0x80);
                sb.append('\t');
                try {
                    String s = d.reset().decode(ByteBuffer.wrap(in)).toString();
                    if (s.codePointCount(0, s.length()) != 1) {
                        throw new IllegalStateException(name + " " + b1 + " " + b2 + ": " + s);
                    }
                    sb.append(Integer.toHexString(s.codePointAt(0)).toUpperCase());
                } catch (java.nio.charset.CharacterCodingException e) {
                    sb.append('-');
                }
            }
        }
        System.out.println(sb);
    }

    public static void main(String[] args) throws Exception {
        System.out.println("# java.version=" + System.getProperty("java.version"));
        table("KSC5601", "EUC-KR", new byte[0]);
        table("GB2312", "GB2312", new byte[0]);
        table("CNS1", "x-EUC-TW", new byte[0]);
        for (int p = 2; p <= 3; p++) {
            table("CNS" + p, "x-EUC-TW", new byte[]{(byte) 0x8E, (byte) (0xA0 + p)});
        }
    }
}
