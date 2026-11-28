// SPDX-License-Identifier: Apache-2.0
//
// Prints the JDK's charsets, the canonical name and then the sorted
// aliases, tab-separated: crates/tika-core/src/java/nio/charsets.txt.
//   docker run --rm -v <this dir>:/w -w /w eclipse-temurin:21-jdk java Dump.java
import java.nio.charset.Charset;
import java.util.TreeSet;

public class Dump {
    public static void main(String[] args) {
        System.out.println("# java.version=" + System.getProperty("java.version"));
        for (Charset c : Charset.availableCharsets().values()) {
            StringBuilder sb = new StringBuilder(c.name());
            for (String a : new TreeSet<>(c.aliases())) {
                sb.append('\t').append(a);
            }
            System.out.println(sb);
        }
    }
}
