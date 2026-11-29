// SPDX-License-Identifier: Apache-2.0
//
// Prints the decode table of every single-byte JDK charset: the name, then
// 256 tab-separated UTF-16 units in hex (FFFD where the JDK decoder
// replaces the byte): crates/tika-core/src/java/nio/single_byte.txt.
// A charset is single-byte when its encoder writes at most one byte per
// char and every byte decodes to exactly one char.
//   docker run --rm -v <this dir>:/w -w /w eclipse-temurin:21-jdk java SingleByte.java
import java.nio.charset.Charset;

public class SingleByte {
    public static void main(String[] args) {
        System.out.println("# java.version=" + System.getProperty("java.version"));
        for (Charset c : Charset.availableCharsets().values()) {
            if (!c.canEncode() || c.newEncoder().maxBytesPerChar() != 1.0f) {
                continue;
            }
            StringBuilder sb = new StringBuilder(c.name());
            boolean single = true;
            for (int b = 0; b < 256 && single; b++) {
                String s = new String(new byte[]{(byte) b}, c);
                if (s.length() != 1) {
                    single = false;
                }
                sb.append('\t').append(String.format("%04X", (int) s.charAt(0)));
            }
            if (single) {
                System.out.println(sb);
            }
        }
    }
}
