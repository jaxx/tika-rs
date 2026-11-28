// SPDX-License-Identifier: Apache-2.0
//
// Prints how JDK 21 parses, builds, prints and compares language tags:
// crates/tika-core/tests/fixtures/locale/jdk21.tsv.
//   docker run --rm -v <this dir>:/w -w /w eclipse-temurin:21-jdk java Loc.java
import java.util.Locale;

public class Loc {
    static String show(Locale l) {
        return l.toLanguageTag() + " | " + l.getLanguage() + "," + l.getScript() + "," + l.getCountry() + "," + l.getVariant() + "," + l.getExtensionKeys();
    }
    public static void main(String[] args) {
        String[] tags = {"zh-yue", "yue", "en", "EN-us", "en_US", "zh-Hant-TW", "zh-hant-tw", "und", "und-Latn", "iw", "in", "ji", "he", "i-klingon", "zh-min-nan", "zh-guoyu", "art-lojban", "en-GB-oed", "en-US-POSIX", "de-DE-1996", "sl-rozaj-biske", "en-a-bbb-x-private", "en-u-ca-gregory-nu-latn", "en-U-NU-latn-CA-gregory", "x-private", "en-x-lvariant-foo", "", "e", "toolongtag", "en-US-x", "en--US", "en-US-", "zh-cmn-Hans-CN", "sgn-BE-FR", "123", "en-123", "en-Latn-US-variant1-a-ext-x-y", "abcd", "abcde", "en-a-x", "fr-FR-u-attr-co-phonebk", "i-default", "no-bok", "cel-gaulish", "en-b-ccc-a-aaa", "EN-LATN-US-Variant", "ja-JP-u-ca-japanese", "th-TH-u-nu-thai", "no-NO-NY", "en-US-u-", "zh-yue-HK", "aaa-bbb-ccc-ddd", "qaa", "en-Zzzz", "mn-Cyrl-MN"};
        for (String t : tags) System.out.println("tag\t" + t + "\t" + show(Locale.forLanguageTag(t)));
        String[][] b = {{"en", null, "US"}, {"EN", "latn", "us"}, {"zh", "Hant", null}, {null, null, null}, {"", "", ""}, {"und", null, null}, {"iw", null, null}, {"e", null, null}, {"en", "Lat", null}, {"en", null, "USA"}, {"en", null, "12"}, {"abcdefghi", null, null}, {"en1", null, null}, {"en", null, "419"}, {"abcde", null, null}, {"en_US", null, null}};
        for (String[] a : b) {
            String r;
            try { r = show(new Locale.Builder().setLanguage(a[0]).setScript(a[1]).setRegion(a[2]).build()); }
            catch (Exception e) { r = "EXC " + e.getClass().getSimpleName() + ": " + e.getMessage(); }
            System.out.println("build\t" + a[0] + "\t" + a[1] + "\t" + a[2] + "\t" + r);
        }
        String[][] eq = {{"en-US", "en-us"}, {"zh-yue", "yue"}, {"en", "en-Latn"}, {"iw", "he"}, {"en-u-ca-gregory-nu-latn", "en-U-NU-latn-CA-gregory"}, {"en-a-bbb", "en-A-BBB"}, {"en-x-a", "en-x-b"}, {"", "und"}, {"de-DE-1996", "de-DE-1996"}, {"EN-LATN-US-Variant", "en-Latn-US-variant"}};
        for (String[] p : eq) System.out.println("eq\t" + p[0] + "\t" + p[1] + "\t" + Locale.forLanguageTag(p[0]).equals(Locale.forLanguageTag(p[1])));
    }
}
