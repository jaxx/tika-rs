// SPDX-License-Identifier: Apache-2.0
//
// Random WebVTT and SubRip through Tika's SubtitleParser; writes
// crates/tika-parser-text/tests/fixtures/java_subtitle_probe.tsv, which
// crates/tika-parser-text/tests/java_subtitle_parity.rs replays.
//   docker run --rm -v <tika-rs>:/w -w /w eclipse-temurin:21-jdk java \
//     -cp 'tools/golden/dist/tika-app.jar:tools/golden/dist/lib/*' tools/text/SubtitleProbe.java
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

import org.apache.tika.io.TikaInputStream;
import org.apache.tika.metadata.HttpHeaders;
import org.apache.tika.metadata.Metadata;
import org.apache.tika.metadata.TikaCoreProperties;
import org.apache.tika.parser.ParseContext;
import org.apache.tika.parser.subtitle.SubtitleParser;
import org.apache.tika.sax.ToXMLContentHandler;

public class SubtitleProbe {
    static final String[] LINE = {"", "", "", " ", "\t", "1", "2", "42", " 7 ", "intro", "id x",
            "00:00:01.000 --> 00:00:04.000", "00:05.000 --> 00:09.000 align:start",
            "00:01:14,440 --> 00:01:15,760", "1:02:03 --> 1:02:04", "00:61.000 --> 00:62.000",
            "00:00:05:042-->00:00:06", "  00:01.5 -->", "123:00:01,000 --> x", "a --> b",
            "WEBVTT", "WEBVTT - title", "WEBVTTS", "NOTE", "NOTE a note", "NOTE\tx", "STYLE",
            "REGION", "Language: de-DE", "language :  en ", "Kind: captions", "﻿WEBVTT",
            "text", "two words", "<i>it</i>", "<b>b</b> <u>u</u>", "<font color=\"#fff\">f</font>",
            "<v Roger>hi", "<c.loud>x</c>", "<00:06.000>t", "a < b", "<x par=5>p</x> q",
            "<a>y</c>", "<p><q></p></q>z", "{\\an8}top", "{not ssa}", "&amp; &lt; &gt;",
            "&nbsp;&lrm;&rlm;", "&#x263A; &#0; &#55296; &#1114112;", "&bogus;", "é ü ☺",
            " sep", "x y", "<", "<b", "-->", "- dash"};
    static final String[] EOL = {"\n", "\n", "\n", "\r\n", "\r", "\r\r\n"};

    static String esc(String s) {
        StringBuilder b = new StringBuilder();
        for (char c : s.toCharArray()) {
            switch (c) {
                case '\\' -> b.append("\\\\");
                case '\t' -> b.append("\\t");
                case '\n' -> b.append("\\n");
                case '\r' -> b.append("\\r");
                default -> b.append(c);
            }
        }
        return b.toString();
    }

    public static void main(String[] args) throws Exception {
        Random r = new Random(11);
        SubtitleParser parser = new SubtitleParser();
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < 3000; i++) {
            boolean vtt = r.nextBoolean();
            String eol = EOL[r.nextInt(EOL.length)];
            StringBuilder doc = new StringBuilder();
            if (vtt && r.nextInt(4) > 0) {
                doc.append("WEBVTT").append(eol);
            }
            int lines = 1 + r.nextInt(14);
            for (int l = 0; l < lines; l++) {
                doc.append(LINE[r.nextInt(LINE.length)]);
                if (l < lines - 1 || r.nextBoolean()) {
                    doc.append(eol);
                }
            }
            String in = doc.toString();
            Metadata m = new Metadata();
            m.set(HttpHeaders.CONTENT_TYPE, vtt ? "text/vtt" : "application/x-subrip");
            ToXMLContentHandler h = new ToXMLContentHandler();
            String err = "";
            try (TikaInputStream tis = TikaInputStream.get(in.getBytes(StandardCharsets.UTF_8))) {
                parser.parse(tis, h, m, new ParseContext());
            } catch (Exception e) {
                err = e.getClass().getName();
            }
            String xml = h.toString();
            String lang = m.get(TikaCoreProperties.LANGUAGE);
            out.append(vtt ? "vtt" : "srt").append('\t').append(esc(in)).append('\t')
               .append(esc(xml)).append('\t')
               .append(m.get(HttpHeaders.CONTENT_TYPE)).append('\t')
               .append(lang == null ? "" : esc(lang)).append('\t').append(err).append('\n');
        }
        Files.writeString(Paths.get("crates/tika-parser-text/tests/fixtures/java_subtitle_probe.tsv"),
                out.toString(), StandardCharsets.UTF_8);
        System.out.println("wrote " + out.length() + " chars");
    }
}
