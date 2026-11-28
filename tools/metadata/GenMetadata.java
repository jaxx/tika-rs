// SPDX-License-Identifier: Apache-2.0
//
// Generates tika-rs metadata constant modules and their parity test from
// the Tika jar by reflection (values) and the Java sources (javadoc).
//
//   MSYS_NO_PATHCONV=1 docker run --rm \
//     -v /mnt/c/projects/claude/tika-rs:/rs -v /mnt/c/projects/claude/tika:/tika:ro \
//     -w /rs eclipse-temurin:21-jdk java -cp "/rs/tools/golden/dist/tika-app.jar:/rs/tools/golden/dist/lib/*" \
//     tools/metadata/GenMetadata.java \
//     /tika/tika-core/src/main/java/org/apache/tika/metadata \
//     crates/tika-core/src/metadata crates/tika-core/tests/metadata_property_constants.rs
//
// Modules already in tika-rs (EXISTING) are not written, only tested.

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeSet;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.apache.tika.metadata.KeyPrefix;
import org.apache.tika.metadata.Property;

public class GenMetadata {
    /** Java class → Rust module; true when tika-rs has it written by hand. */
    static final Map<String, String> MODULES = new LinkedHashMap<>();
    static final Map<String, Boolean> EXISTING = new LinkedHashMap<>();

    static void mod(String cls, String module, boolean existing) {
        MODULES.put(cls, module);
        EXISTING.put(cls, existing);
    }

    static {
        mod("AccessPermissions", "access_permissions", true);
        mod("DublinCore", "dublin_core", true);
        mod("ExternalProcess", "external_process", true);
        mod("Geographic", "geographic", true);
        mod("HttpHeaders", "http_headers", true);
        mod("Office", "office", true);
        mod("OfficeOpenXMLExtended", "office_open_xml_extended", true);
        mod("TIFF", "tiff", true);
        mod("TikaCoreProperties", "tika_core_properties", true);
        mod("TikaPagedText", "tika_paged_text", true);
        mod("XMP", "xmp", true);
        mod("XMPDM", "xmpdm", true);
        mod("Audio", "audio", false);
        mod("ClimateForecast", "climate_forecast", false);
        mod("DWG", "dwg", false);
        mod("Database", "database", false);
        mod("Epub", "epub", false);
        mod("FileSystem", "file_system", false);
        mod("Font", "font", false);
        mod("Google", "google", false);
        mod("HTML", "html", false);
        mod("IDML", "idml", false);
        mod("IPTC", "iptc", false);
        mod("ISO19115", "iso19115", false);
        mod("Icon", "icon", false);
        mod("Jupyter", "jupyter", false);
        mod("MAPI", "mapi", false);
        mod("MIF", "mif", false);
        mod("MachineMetadata", "machine_metadata", false);
        mod("Message", "message", false);
        mod("Mobi", "mobi", false);
        mod("OfficeOpenXMLCore", "office_open_xml_core", false);
        mod("OneNote", "one_note", false);
        mod("PDF", "pdf", false);
        mod("PST", "pst", false);
        mod("PagedText", "paged_text", false);
        mod("Photoshop", "photoshop", false);
        mod("QuattroPro", "quattro_pro", false);
        mod("QuickTime", "quick_time", false);
        mod("RTFMetadata", "rtf_metadata", false);
        mod("ReadabilityMetadata", "readability_metadata", false);
        mod("Rendering", "rendering", false);
        mod("Video", "video", false);
        mod("WARC", "warc", false);
        mod("WordPerfect", "word_perfect", false);
        mod("XMPDC", "xmpdc", false);
        mod("XMPIdq", "xmp_idq", false);
        mod("XMPMM", "xmpmm", false);
        mod("XMPPDF", "xmppdf", false);
        mod("XMPRights", "xmp_rights", false);
        mod("XMPTIFF", "xmptiff", false);
        mod("Zip", "zip", false);
    }

    /** Where each constant Property object lives: identity → module::FIELD. */
    static final Map<Property, String[]> HOME = new IdentityHashMap<>();

    public static void main(String[] args) throws Exception {
        Path src = Path.of(args[0]);
        Path out = Path.of(args[1]);
        Path test = Path.of(args[2]);
        Map<String, List<Field>> fields = new LinkedHashMap<>();
        for (String cls : MODULES.keySet()) {
            Class<?> c = Class.forName("org.apache.tika.metadata." + cls);
            if (c.getDeclaredClasses().length > 0 && !cls.equals("TikaCoreProperties")) {
                System.err.println("nested types in " + cls + ": " + List.of(c.getDeclaredClasses()));
            }
            List<Field> fs = new ArrayList<>();
            for (Field f : c.getDeclaredFields()) {
                if (Modifier.isStatic(f.getModifiers()) && !f.isSynthetic()) {
                    f.setAccessible(true);
                    fs.add(f);
                    if (f.get(null) instanceof Property p) {
                        HOME.putIfAbsent(p, new String[] {MODULES.get(cls), rust(f.getName())});
                    }
                }
            }
            fields.put(cls, fs);
        }
        StringBuilder t = new StringBuilder();
        t.append("// SPDX-License-Identifier: Apache-2.0\n\n");
        t.append("//! Every property constant of tika-core's metadata interfaces against\n");
        t.append("//! the Java constant: name, shape, value type, internal flag, choices\n");
        t.append("//! and, for a composite, its primary and secondary names. Generated by\n");
        t.append("//! `tools/metadata/GenMetadata.java` from the Tika jar.\n\n");
        t.append("use tika_core::metadata::*;\n\n");
        t.append("#[allow(clippy::too_many_arguments)]\n");
        t.append("fn check(\n    p: &Property,\n    name: &str,\n    property_type: &str,\n"
                + "    value_type: &str,\n    internal: bool,\n    choices: &[&str],\n"
                + "    primary: &str,\n    secondary: &[&str],\n) {\n");
        t.append("    assert_eq!(name, p.name());\n");
        t.append("    assert_eq!(property_type, p.property_type().to_string(), \"{name}\");\n");
        t.append("    assert_eq!(value_type, p.value_type().to_string(), \"{name}\");\n");
        t.append("    assert_eq!(internal, p.is_internal(), \"{name}\");\n");
        t.append("    let found: Vec<&str> = p\n        .choices()\n        .map(|c| c.iter().map(String::as_str).collect())\n        .unwrap_or_default();\n");
        t.append("    assert_eq!(choices, found.as_slice(), \"{name}\");\n");
        t.append("    assert_eq!(primary, p.primary_property().name(), \"{name}\");\n");
        t.append("    let found: Vec<&str> = p\n        .secondary_extract_properties()\n        .map(|s| s.iter().map(Property::name).collect())\n        .unwrap_or_default();\n");
        t.append("    assert_eq!(secondary, found.as_slice(), \"{name}\");\n}\n");
        int total = 0;
        for (Map.Entry<String, List<Field>> e : fields.entrySet()) {
            String cls = e.getKey();
            String module = MODULES.get(cls);
            String source = Files.readString(src.resolve(cls + ".java"), StandardCharsets.UTF_8);
            if (!EXISTING.get(cls)) {
                Files.writeString(out.resolve(module + ".rs"), module(cls, e.getValue(), source),
                        StandardCharsets.UTF_8);
            }
            StringBuilder body = new StringBuilder();
            for (Field f : e.getValue()) {
                Object v = f.get(null);
                if (v instanceof Property p) {
                    total++;
                    body.append("    check(\n        &").append(module).append("::").append(rust(f.getName()))
                            .append(",\n        ").append(str(p.getName()))
                            .append(",\n        ").append(str(p.getPropertyType().name()))
                            .append(",\n        ").append(str(p.getValueType().name()))
                            .append(",\n        ").append(p.isInternal())
                            .append(",\n        &[").append(choices(p)).append("]")
                            .append(",\n        ").append(str(p.getPrimaryProperty().getName()))
                            .append(",\n        &[").append(secondaries(p)).append("],\n    );\n");
                }
            }
            if (body.length() > 0) {
                t.append("\n// Java: ").append(cls).append("\n#[test]\nfn ").append(module).append("() {\n")
                        .append(body).append("}\n");
            }
        }
        Files.writeString(test, t.toString(), StandardCharsets.UTF_8);
        System.err.println(total + " properties");
    }

    static String choices(Property p) {
        if (p.getChoices() == null) {
            return "";
        }
        List<String> out = new ArrayList<>();
        for (String c : new TreeSet<>(p.getChoices())) {
            out.add(str(c));
        }
        return String.join(", ", out);
    }

    static String secondaries(Property p) {
        if (p.getSecondaryExtractProperties() == null) {
            return "";
        }
        List<String> out = new ArrayList<>();
        for (Property s : p.getSecondaryExtractProperties()) {
            out.add(str(s.getName()));
        }
        return String.join(", ", out);
    }

    static String str(String s) {
        StringBuilder b = new StringBuilder("\"");
        for (char c : s.toCharArray()) {
            switch (c) {
                case '"' -> b.append("\\\"");
                case '\\' -> b.append("\\\\");
                case '\n' -> b.append("\\n");
                case '\t' -> b.append("\\t");
                default -> {
                    if (c < 0x20 || c > 0x7e) {
                        b.append(String.format("\\u{%x}", (int) c));
                    } else {
                        b.append(c);
                    }
                }
            }
        }
        return b.append('"').toString();
    }

    /** Rust constant names are upper case (Java has `MACHINE_x86_32`). */
    static String rust(String name) {
        return name.toUpperCase(java.util.Locale.ROOT);
    }

    static boolean reserved(String name) {
        return name.startsWith("tk:") || name.startsWith("X-TIKA:");
    }

    /** The factory call that builds a non-composite property. */
    static String factory(Property p) {
        String kind = switch (p.getPropertyType()) {
            case SIMPLE -> switch (p.getValueType()) {
                case BOOLEAN -> "boolean";
                case CLOSED_CHOICE -> "closed_choice";
                case OPEN_CHOICE -> "open_choice";
                case DATE -> "date";
                case INTEGER -> "integer";
                case RATIONAL -> "rational";
                case REAL -> "real";
                case TEXT -> "text";
                case URI -> "uri";
                case JSON -> "json";
                default -> null;
            };
            case BAG -> switch (p.getValueType()) {
                case DATE -> "date_bag";
                case TEXT -> "text_bag";
                default -> null;
            };
            case SEQ -> switch (p.getValueType()) {
                case INTEGER -> "integer_sequence";
                case REAL -> "real_seq";
                case BOOLEAN -> "boolean_seq";
                default -> null;
            };
            default -> null;
        };
        if (kind == null) {
            throw new IllegalStateException("no factory for " + p.getName() + " "
                    + p.getPropertyType() + " " + p.getValueType());
        }
        String fn = (reserved(p.getName()) ? "reserved_" : "")
                + (p.isInternal() ? "internal_" : "external_") + kind;
        String call = "Property::" + fn + "(" + str(p.getName());
        if (p.getChoices() != null) {
            call += ", &[" + choices(p) + "]";
        }
        return call + ")";
    }

    /** A reference to a constant, or the property built inline. */
    static String ref(Property p, String module) {
        String[] home = HOME.get(p);
        if (home != null) {
            return home[0].equals(module) ? home[1] : home[0] + "::" + home[1];
        }
        return null;
    }

    static String expr(Property p, String module, String self) {
        if (p.getPropertyType() != Property.PropertyType.COMPOSITE) {
            return factory(p);
        }
        Property primary = p.getPrimaryProperty();
        String pr = ref(primary, module);
        String primaryExpr = pr != null && !pr.equals(self) ? "&" + pr : "&" + factory(primary);
        List<String> secs = new ArrayList<>();
        for (Property s : p.getSecondaryExtractProperties()) {
            String r = ref(s, module);
            secs.add(r != null ? r + ".clone()" : factory(s));
        }
        String secondary = secs.size() == 1 && secs.get(0).endsWith(".clone()")
                ? "std::slice::from_ref(&*" + secs.get(0).replace(".clone()", "") + ")"
                : "&[" + String.join(", ", secs) + "]";
        return "Property::composite(\n        " + primaryExpr + ",\n        " + secondary + ",\n    )";
    }

    static String module(String cls, List<Field> fs, String source) throws Exception {
        String module = MODULES.get(cls);
        StringBuilder b = new StringBuilder("// SPDX-License-Identifier: Apache-2.0\n\n");
        b.append("//! Port of `org.apache.tika.metadata.").append(cls).append("`.\n");
        String classDoc = classDoc(cls, source);
        if (!classDoc.isEmpty()) {
            b.append("//!\n").append(wrap(classDoc, "//! "));
        }
        b.append("\n");
        boolean needsLazy = false;
        boolean needsPrefix = false;
        StringBuilder consts = new StringBuilder();
        StringBuilder props = new StringBuilder();
        StringBuilder prefixes = new StringBuilder();
        List<String> prefixNames = new ArrayList<>();
        StringBuilder groups = new StringBuilder();
        for (Field f : fs) {
            Object v = f.get(null);
            String doc = fieldDoc(f.getName(), source);
            if (v instanceof Property p) {
                if (!doc.isEmpty()) {
                    props.append(wrap(doc, "    /// "));
                }
                props.append("    ").append(rust(f.getName())).append(" = ").append(expr(p, module, rust(f.getName())))
                        .append(";\n");
            } else if (v instanceof KeyPrefix k) {
                needsLazy = true;
                needsPrefix = true;
                Field pf = KeyPrefix.class.getDeclaredField("prefix");
                Field df = KeyPrefix.class.getDeclaredField("description");
                Field vf = KeyPrefix.class.getDeclaredField("provenance");
                pf.setAccessible(true);
                df.setAccessible(true);
                vf.setAccessible(true);
                String factory = vf.get(k).toString().equals("TOOL") ? "tool" : "file";
                if (!doc.isEmpty()) {
                    prefixes.append(wrap(doc, "/// "));
                }
                prefixes.append("pub static ").append(rust(f.getName())).append(": LazyLock<KeyPrefix> =\n")
                        .append("    LazyLock::new(|| KeyPrefix::").append(factory).append("(")
                        .append(str((String) pf.get(k))).append(", ").append(str((String) df.get(k)))
                        .append("));\n\n");
                prefixNames.add(rust(f.getName()));
            } else if (v instanceof Property[] arr) {
                needsLazy = true;
                if (!doc.isEmpty()) {
                    groups.append(wrap(doc, "/// "));
                }
                List<String> items = new ArrayList<>();
                for (Property p : arr) {
                    items.add(ref(p, module) + ".clone()");
                }
                groups.append("pub static ").append(rust(f.getName())).append(": LazyLock<Vec<Property>> =\n")
                        .append("    LazyLock::new(|| vec![").append(String.join(", ", items))
                        .append("]);\n\n");
            } else {
                if (!doc.isEmpty()) {
                    consts.append(wrap(doc, "/// "));
                }
                String type;
                String value;
                if (v instanceof String s) {
                    type = "&str";
                    value = str(s);
                } else if (v instanceof Integer i) {
                    type = "i32";
                    value = i.toString();
                } else if (v instanceof Long l) {
                    type = "i64";
                    value = l.toString();
                } else if (v instanceof Boolean z) {
                    type = "bool";
                    value = z.toString();
                } else if (v instanceof String[] arr) {
                    type = "[&str; " + arr.length + "]";
                    List<String> items = new ArrayList<>();
                    for (String s : arr) {
                        items.add(str(s));
                    }
                    value = "[" + String.join(", ", items) + "]";
                } else {
                    throw new IllegalStateException(cls + "." + rust(f.getName()) + ": " + f.getType());
                }
                consts.append("pub const ").append(rust(f.getName())).append(": ").append(type).append(" = ")
                        .append(value).append(";\n");
            }
        }
        boolean usesProperty = props.length() > 0;
        if (needsLazy) {
            b.append("use std::sync::LazyLock;\n\n");
        }
        List<String> imports = new ArrayList<>();
        if (needsPrefix) {
            imports.add("KeyPrefix");
        }
        if (usesProperty || groups.length() > 0) {
            imports.add("Property");
        }
        for (String other : MODULES.values()) {
            if (!other.equals(module) && (props.indexOf(other + "::") >= 0 || groups.indexOf(other + "::") >= 0)) {
                imports.add(other);
            }
        }
        if (!imports.isEmpty()) {
            b.append("use super::{").append(String.join(", ", imports)).append("};\n\n");
        }
        // import the referenced modules by path
        String propsText = props.toString();
        b.append(consts);
        if (consts.length() > 0) {
            b.append("\n");
        }
        b.append(prefixes);
        b.append(groups);
        if (!prefixNames.isEmpty()) {
            b.append("pub(crate) fn register_prefixes() {\n");
            for (String n : prefixNames) {
                b.append("    LazyLock::force(&").append(n).append(");\n");
            }
            b.append("}\n\n");
        }
        if (usesProperty) {
            b.append("properties! {\n").append(propsText).append("}\n");
        } else {
            b.append("pub(crate) fn register_all() {}\n");
        }
        if (cls.equals("MachineMetadata")) {
            b.append(ENDIAN);
        }
        return b.toString();
    }

    /** `MachineMetadata.Endian`: a value class, not a property. */
    static final String ENDIAN = """

            /// Byte order of a machine format. Java `MachineMetadata.Endian`
            /// (a final class with two constants).
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
            pub struct Endian {
                name: &'static str,
                msb: bool,
            }

            impl Endian {
                pub const LITTLE: Endian = Endian {
                    name: "Little",
                    msb: false,
                };
                pub const BIG: Endian = Endian {
                    name: "Big",
                    msb: true,
                };

                pub fn get_name(&self) -> &'static str {
                    self.name
                }

                pub fn is_msb(&self) -> bool {
                    self.msb
                }
            }
            """;

    static final Pattern TAG = Pattern.compile("\\{@(?:code|literal) ([^}]*)\\}");
    static final Pattern LINK = Pattern.compile("\\{@link(?:plain)? ([^} ]*)(?: ([^}]*))?\\}");

    static String clean(String javadoc) {
        StringBuilder text = new StringBuilder();
        for (String line : javadoc.split("\n")) {
            String l = line.strip();
            if (l.startsWith("/**")) {
                l = l.substring(3);
            }
            if (l.endsWith("*/")) {
                l = l.substring(0, l.length() - 2);
            }
            l = l.strip();
            if (l.startsWith("*")) {
                l = l.substring(1).strip();
            }
            if (l.startsWith("@")) {
                if (l.startsWith("@deprecated")) {
                    l = "Deprecated:" + l.substring("@deprecated".length());
                } else {
                    break;
                }
            }
            text.append(l).append('\n');
        }
        String s = text.toString();
        Matcher m = TAG.matcher(s);
        s = m.replaceAll(r -> Matcher.quoteReplacement("`" + r.group(1) + "`"));
        m = LINK.matcher(s);
        s = m.replaceAll(r -> Matcher.quoteReplacement(r.group(2) != null ? r.group(2)
                : "`" + r.group(1).replace('#', '.').replaceAll("^\\.", "") + "`"));
        s = s.replaceAll("(?i)<p>|</p>|<br\\s*/?>", "\n\n").replaceAll("(?i)<li>", "\n\n- ")
                .replaceAll("<[^>]+>", "").replace("&lt;", "<").replace("&gt;", ">")
                .replace("&amp;", "&").replace("&mdash;", "—").replace("&nbsp;", " ");
        // paragraphs
        StringBuilder out = new StringBuilder();
        for (String para : s.split("\n\\s*\n")) {
            String p = para.replaceAll("\\s+", " ").strip();
            if (!p.isEmpty()) {
                if (out.length() > 0) {
                    out.append("\n\n");
                }
                out.append(p);
            }
        }
        return out.toString();
    }

    static String fieldDoc(String name, String source) {
        Pattern p = Pattern.compile("/\\*\\*((?:(?!\\*/).)*)\\*/\\s*(?:@[\\w.]+(?:\\([^)]*\\))?\\s*)*"
                + "(?:(?:public|static|final)\\s+)*[\\w.<>\\[\\]]+\\s+" + name + "\\s*=", Pattern.DOTALL);
        Matcher m = p.matcher(source);
        String doc = m.find() ? clean("/**" + m.group(1) + "*/") : "";
        Pattern dep = Pattern.compile("@Deprecated\\s*(?:\\([^)]*\\)\\s*)?(?:(?:public|static|final)\\s+)*"
                + "[\\w.<>\\[\\]]+\\s+" + name + "\\s*=");
        if (dep.matcher(source).find() && !doc.contains("Deprecated")) {
            doc = doc.isEmpty() ? "Deprecated." : doc + "\n\nDeprecated.";
        }
        return doc;
    }

    static String classDoc(String cls, String source) {
        Pattern p = Pattern.compile("/\\*\\*((?:(?!\\*/).)*)\\*/\\s*(?:@[\\w.]+(?:\\([^)]*\\))?\\s*)*"
                + "public\\s+(?:final\\s+)?(?:interface|class)\\s+" + cls + "\\b", Pattern.DOTALL);
        Matcher m = p.matcher(source);
        return m.find() ? clean("/**" + m.group(1) + "*/") : "";
    }

    static String wrap(String text, String prefix) {
        StringBuilder out = new StringBuilder();
        int width = 79 - prefix.length();
        boolean firstPara = true;
        for (String para : text.split("\n\n")) {
            if (!firstPara) {
                out.append(prefix.stripTrailing()).append('\n');
            }
            firstPara = false;
            StringBuilder line = new StringBuilder();
            for (String word : para.split(" ")) {
                if (line.length() > 0 && line.length() + 1 + word.length() > width) {
                    out.append(prefix).append(line).append('\n');
                    line.setLength(0);
                }
                if (line.length() > 0) {
                    line.append(' ');
                }
                line.append(word);
            }
            if (line.length() > 0) {
                out.append(prefix).append(line).append('\n');
            }
        }
        return out.toString();
    }
}
