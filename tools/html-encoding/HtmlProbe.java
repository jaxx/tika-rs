// SPDX-License-Identifier: Apache-2.0
//
// Prints what Tika's HTML encoding detectors find in byte strings: one line
// per input, the input in hex, then HtmlEncodingDetector's and
// StandardHtmlEncodingDetector's charset name (or "-"). Then how the two
// WHATWG charsets of the module decode: "decode", charset, input hex and
// the UTF-16 units of the result in hex.
// Output: crates/tika-encoding-detector-html/tests/fixtures/java_html_probe.tsv
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk \
//     java -cp tools/golden/dist/tika-app.jar tools/html-encoding/HtmlProbe.java
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.util.List;

import org.apache.tika.detect.EncodingDetector;
import org.apache.tika.detect.EncodingResult;
import org.apache.tika.detect.html.HtmlEncodingDetector;
import org.apache.tika.io.TikaInputStream;
import org.apache.tika.metadata.Metadata;
import org.apache.tika.parser.ParseContext;
import org.apache.tika.parser.html.charsetdetector.StandardHtmlEncodingDetector;
import org.apache.tika.parser.html.charsetdetector.charsets.ReplacementCharset;
import org.apache.tika.parser.html.charsetdetector.charsets.XUserDefinedCharset;

public class HtmlProbe {
    static final String[] INPUTS = {
        "", "<meta>", "<meta charset=utf-8>", "<META CHARSET=UTF-8>",
        "<meta charset='unicode'>", "<meta charset=unicode>", "<meta charset=UTF-32LE>",
        "<meta charset=iso-8859-10>", "<meta charset=iso-8859-14>", "<meta charset=iso-8859-16>",
        "<meta charset=latin6>", "<meta charset=iso-8859-8-i>", "<meta charset=logical>",
        "<meta charset=hz-gb-2312>", "<meta charset=iso-2022-cn>", "<meta charset=replacement>",
        "<meta charset=x-user-defined>", "<meta charset=big5-hkscs>", "<meta charset=cp949>",
        "<meta charset=koi8-ru>", "<meta charset=ibm437>", "<meta charset=cp437>",
        "<meta charset=win1250>", "<meta charset=iso8859_2>", "<meta charset=\"x-sjis\">",
        "<meta charset=utf8mb4>", "<meta charset=none>", "<meta charset=>",
        "<!-- <meta charset=koi8-r> --><meta charset=windows-1251>",
        "<!-- <meta charset=koi8-r>", "<!-- <meta charset=koi8-r>\n",
        "<!-- x\n<meta charset=koi8-r>\n", "<!-- x\n<meta charset=koi8-r>\nmore",
        "<meta name=x content='text/html; charset=koi8-r'>",
        "<meta http-equiv=Content-Type content='text/html; charset=koi8-r'>",
        "<meta http-equiv='content-type' content='text/html; charset=\"koi8-r'>",
        "<meta content=\"charset='koi8-r'\" http-equiv=content-type>",
        "<meta content=\"charset='koi8-r\" http-equiv=content-type>",
        "<meta\tcharset=koi8-r>", "<  meta charset=koi8-r>", "<meta/charset=koi8-r>",
        "<meta charset = koi8-r >", "<meta charset=é>", "<meta charset=koi8-ré>",
        "<meta é=x charset=koi8-r>", "<meta x=é charset=koi8-r>",
        "<meta charset=windows-1252><meta charset=koi8-r>", "<meta charset=bogus charset=koi8-r>",
        "<metacharset=koi8-r>", "<meta  data-charset=koi8-r>", "<meta x-charset=koi8-r>",
        "<meta charset=:koi8-r>", "<meta charset=koi8-r:>", "<meta charset=x.y>",
        "<meta charset=utf-16>", "<meta charset=utf-16be>", "<meta charset=x-utf-16le-bom>",
        "<meta charset=utf-32>", "<meta charset=UTF_16LE>", "<p a='<meta charset=koi8-r>'>",
        "<? <meta charset=koi8-r> ?><meta charset=windows-1251>", "<!--><meta charset=koi8-r>",
        "<!---><meta charset=koi8-r>-->", "</ <meta charset=koi8-r>",
        "<a\n<meta charset=koi8-r>", "<meta charset=\"koi8-r\"/ >", "<meta charset=koi8-r/>",
        "ï»¿<meta charset=koi8-r>", "<meta charset='  koi8-r  '>",
        "<meta charset=\"\">", "<meta charset>", "<meta charset=ks_c_5601-1987>",
        "<meta charset=sun_eu_greek>", "<meta charset=x-mac-ukrainian>", "<meta charset=dos-874>",
        "<meta charset=csiso2022kr>", "<meta charset=iso-2022-kr>", "<meta charset=gb_2312-80>",
    };
    static final String[] DECODES = {"", "41", "80", "FF", "4180FF", "00417F"};

    static String hex(byte[] b) {
        StringBuilder sb = new StringBuilder();
        for (byte x : b) sb.append(String.format("%02X", x & 0xFF));
        return sb.toString();
    }

    static String detect(EncodingDetector d, byte[] bytes) throws Exception {
        try (TikaInputStream tis = TikaInputStream.get(bytes)) {
            List<EncodingResult> r = d.detect(tis, new Metadata(), new ParseContext());
            return r.isEmpty() ? "-" : r.get(0).getCharset().name();
        }
    }

    public static void main(String[] args) throws Exception {
        System.out.println("# java.version=" + System.getProperty("java.version"));
        for (String s : INPUTS) {
            // the inputs are Latin-1: each char is one byte
            byte[] bytes = s.getBytes(StandardCharsets.ISO_8859_1);
            System.out.println(hex(bytes) + "\t" + detect(new HtmlEncodingDetector(), bytes)
                    + "\t" + detect(new StandardHtmlEncodingDetector(), bytes));
        }
        for (Charset cs : new Charset[]{new ReplacementCharset(), new XUserDefinedCharset()}) {
            for (String h : DECODES) {
                byte[] bytes = new byte[h.length() / 2];
                for (int i = 0; i < bytes.length; i++) {
                    bytes[i] = (byte) Integer.parseInt(h.substring(2 * i, 2 * i + 2), 16);
                }
                StringBuilder units = new StringBuilder();
                for (char c : new String(bytes, cs).toCharArray()) {
                    units.append(String.format("%04X", (int) c));
                }
                System.out.println("decode\t" + cs.name() + "\t" + h + "\t" + units);
            }
        }
    }
}
