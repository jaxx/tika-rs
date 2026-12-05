// SPDX-License-Identifier: Apache-2.0

//! Port of `TikaCLITest` (tika-app), plus parity tests against Java's
//! output. `fixtures/java/*.out` is what Java's `TikaCLI <options>
//! blob.bin` printed (tika-app 4.3.0-SNAPSHOT, no other files
//! configured); `list-supported-types.out` leaves out the `parser:`
//! lines, which need parsers that are not ported. Tests that need
//! unported parsers or features are ignored, each with its reason.

use std::io;
use std::path::{Path, PathBuf};

use tika_core::error::TikaError;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn blob() -> String {
    fixture("blob.bin").to_string_lossy().into_owned()
}

fn java_out(name: &str) -> String {
    std::fs::read_to_string(fixture(&format!("java/{name}.out"))).unwrap()
}

/// `resourcePrefix + name`: a `file:` URL into tika-app's test data.
fn resource(name: &str) -> String {
    let p = tika_golden::tika_src()
        .join("tika-app/src/test/resources/test-data")
        .join(name);
    let p = p.to_string_lossy().replace('\\', "/");
    if p.starts_with('/') {
        format!("file:{p}")
    } else {
        format!("file:/{p}")
    }
}

fn run_with_stdin(args: &[&str], stdin: Vec<u8>) -> (Vec<u8>, Result<(), TikaError>) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut out = Vec::new();
    let result = tika_cli::main(&args, &mut out, Box::new(io::Cursor::new(stdin)));
    (out, result)
}

fn run(args: &[&str]) -> (String, Result<(), TikaError>) {
    let (out, result) = run_with_stdin(args, Vec::new());
    (String::from_utf8(out).unwrap(), result)
}

/// `getParamOutContent(params)`: the output of a run that succeeds.
fn get_param_out_content(args: &[&str]) -> String {
    let (out, result) = run(args);
    if let Err(e) = result {
        panic!("{args:?}: {}", e.java_to_string());
    }
    out
}

fn error(args: &[&str]) -> String {
    run(args).1.expect_err("an exception").java_to_string()
}

/// `tk:parse-time-millis` differs from run to run.
fn mask_parse_time(s: &str) -> String {
    let key = "\"tk:parse-time-millis\"";
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(key) {
        let after = &rest[i + key.len()..];
        let open = after.find('"').unwrap();
        let close = after[open + 1..].find('"').unwrap();
        out.push_str(&rest[..i + key.len()]);
        out.push_str(&after[..open]);
        out.push_str("\"N\"");
        rest = &after[open + close + 2..];
    }
    out.push_str(rest);
    out
}

// Java: TikaCLITest#testListParserDetail
#[test]
#[ignore = "needs parsers that are not ported yet (an ODF type in the list)"]
fn test_list_parser_detail() {
    let content = get_param_out_content(&["--list-parser-detail"]);
    assert!(content.contains("application/vnd.oasis.opendocument.text-web"));
    let content = get_param_out_content(&["--list-parser-details"]);
    assert!(content.contains("application/vnd.oasis.opendocument.text-web"));
}

// Java: TikaCLITest#testListParsers
#[test]
#[ignore = "needs parsers that are not ported yet (IWorkPackageParser)"]
fn test_list_parsers() {
    let content = get_param_out_content(&["--list-parser"]);
    assert!(content.contains("org.apache.tika.parser.iwork.IWorkPackageParser"));
}

// Java: TikaCLITest#testTextMainUsesReadability
#[test]
fn test_text_main_uses_readability() {
    let para = "<p>The committee met on Tuesday, and after a long debate, it voted to adopt the proposal, which had been revised twice since the spring.</p>";
    let extract_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("text_main_uses_readability");
    std::fs::create_dir_all(&extract_dir).unwrap();
    let page = extract_dir.join("article.html");
    std::fs::write(
        &page,
        format!(
            "<html><head><title>Council vote passes after long debate</title></head><body>\
             <nav><a href=\"/\">Most read nav link</a></nav><article>{}</article></body></html>",
            para.repeat(8)
        ),
    )
    .unwrap();
    let page = page.to_string_lossy();

    let main = get_param_out_content(&["-T", &page]);
    assert!(main.contains("committee met on Tuesday"), "{main}");
    assert!(!main.contains("Most read nav link"), "{main}");

    assert!(get_param_out_content(&["-t", &page]).contains("Most read nav link"));
}

// Java: TikaCLITest#testXMLOutput
#[test]
fn test_xml_output() {
    let alice = resource("alice.cli.test");
    let content = get_param_out_content(&["-x", &alice]);
    assert!(content.contains("?xml version=\"1.0\" encoding=\"UTF-8\"?"));
    let content = get_param_out_content(&["-x", "--digest=sha256", &alice]);
    assert!(content.contains("<meta name=\"tk:digest:SHA-256\" content=\"e90779adbac09c4ee"));
}

// Java: TikaCLITest#testHTMLOutput
#[test]
fn test_html_output() {
    let alice = resource("alice.cli.test");
    let content = get_param_out_content(&["-h", &alice]);
    assert!(content.contains("html xmlns=\"http://www.w3.org/1999/xhtml"));
    assert!(
        content.contains("<title></title>"),
        "Expanded <title></title> element should be present"
    );
    let content = get_param_out_content(&["-h", "--digest=sha384", &alice]);
    assert!(content.contains("<meta name=\"tk:digest:SHA-384\" content=\"c69ea023f5da95a026"));
}

// Java: TikaCLITest#testTextOutput
#[test]
#[ignore = "needs the text parser, not ported yet"]
fn test_text_output() {
    let content = get_param_out_content(&["-t", &resource("alice.cli.test")]);
    assert!(content.contains("finished off the cake"));
}

// Java: TikaCLITest#testSingleDashLongNamesAreRejected
#[test]
fn test_single_dash_long_names_are_rejected() {
    let alice = resource("alice.cli.test");
    for arg in [
        "-config=tika-config.json",
        "-encoding=UTF-8",
        "-password=secret",
        "-pretty-print",
        "-client=http://localhost:9998/",
    ] {
        let e = error(&[arg, &alice]);
        assert!(
            e.starts_with("java.lang.IllegalArgumentException: "),
            "{arg} -> {e}"
        );
        assert!(e.contains("two dashes"), "{arg} -> {e}");
    }
}

// Java: TikaCLITest#testForkTimeoutFlagRemoved
#[test]
fn test_fork_timeout_flag_removed() {
    let e = error(&["--fork-timeout=60000", &resource("alice.cli.test")]);
    assert!(e.starts_with("java.lang.IllegalArgumentException: "));
    assert!(e.contains("--task-timeout"));
    assert!(e.contains("--progress-timeout"));
}

// Java: TikaCLITest#testTaskAndProgressTimeoutFlagsAreRecognized
#[test]
fn test_task_and_progress_timeout_flags_are_recognized() {
    // the flags are accepted; the content check needs the text parser
    get_param_out_content(&[
        "-t",
        "--task-timeout=30000",
        "--progress-timeout=10000",
        &resource("alice.cli.test"),
    ]);
}

// Java: TikaCLITest#testContentAllOutput
#[test]
fn test_content_all_output() {
    let out = get_param_out_content(&["-A", &resource("testJsonMultipleInts.html")]);
    assert!(out.contains("this is a title"));
    assert!(out.contains("body"));
}

// Java: TikaCLITest#testMetadataOutput
#[test]
fn test_metadata_output() {
    let alice = resource("alice.cli.test");
    let content = get_param_out_content(&["-m", &alice]);
    assert!(content.contains("text/plain"));
    let content = get_param_out_content(&["-m", "--digest=SHA512", &alice]);
    assert!(content.contains("text/plain"));
    assert!(content.contains("tk:digest:SHA-512: dd459d99bc19ff78fd31fbae46e0"));
}

// Java: TikaCLITest#testJsonMetadataOutput
#[test]
fn test_json_metadata_output() {
    let json = get_param_out_content(&[
        "--json",
        "--digest=MD2",
        &resource("testJsonMultipleInts.html"),
    ]);
    // TIKA-1310
    assert!(json.contains("\"html:fb:admins\":\"1,2,3,4\","), "{json}");
    assert!(json.contains("\"tk:digest:MD2\":"), "{json}");
}

// Java: TikaCLITest#testMetadataSetAfterEndDocumentIsOutput
#[test]
#[ignore = "needs the PDF parser, not ported yet"]
fn test_metadata_set_after_end_document_is_output() {}

// Java: TikaCLITest#testJsonMetadataPrettyPrintOutput
#[test]
fn test_json_metadata_pretty_print_output() {
    let json = get_param_out_content(&["--json", "-r", &resource("testJsonMultipleInts.html")]);
    assert!(
        json.contains(
            "org.apache.tika.parser.DefaultParser\", \"org.apache.tika.parser.html.JSoupParser"
        ),
        "{json}"
    );
    // test pretty-print alphabetic sort of keys
    let enc = json.find("\"Content-Encoding\"");
    let fb = json.find("fb:admins");
    let title = json.find("\"dc:title\"");
    assert!(enc.is_some() && fb.is_some() && enc < fb);
    assert!(fb.is_some() && title.is_some() && fb > title);
}

// Java: TikaCLITest#testJsonRecursiveWritesOnContainerException
#[test]
#[ignore = "needs --config (TikaLoader) and the gzip parser, not ported yet"]
fn test_json_recursive_writes_on_container_exception() {}

// Java: TikaCLITest#testDefaultPDFIncrementalUpdateSettings
#[test]
#[ignore = "needs the PDF parser, not ported yet"]
fn test_default_pdf_incremental_update_settings() {}

// Java: TikaCLITest#testExtractJavascript
#[test]
#[ignore = "needs the PDF parser, not ported yet"]
fn test_extract_javascript() {}

// Java: TikaCLITest#testMacros
#[test]
#[ignore = "needs the OLE (PowerPoint) parser, not ported yet"]
fn test_macros() {}

// Java: TikaCLITest#testRUnpack
#[test]
#[ignore = "-Z (unpack) needs Tika Pipes, not ported yet"]
fn test_r_unpack() {}

// Java: TikaCLITest#testPSTRUnpack
#[test]
#[ignore = "-Z (unpack) needs Tika Pipes, not ported yet"]
fn test_pst_r_unpack() {}

// Java: TikaCLITest#testLanguageOutput
#[test]
fn test_language_output() {
    // Java prints "en"; no language detector is ported
    let e = error(&["-l", &resource("alice.cli.test")]);
    assert_eq!(
        "java.lang.IllegalStateException: No language detectors available",
        e
    );
}

// Java: TikaCLITest#testDetectOutput
#[test]
fn test_detect_output() {
    let content = get_param_out_content(&["-d", &resource("alice.cli.test")]);
    assert!(content.contains("text/plain"));
}

// Java: TikaCLITest#testListMetModels
#[test]
fn test_list_met_models() {
    let content = get_param_out_content(&["--list-met-models", "-x", &resource("alice.cli.test")]);
    assert!(content.contains("text/plain"));
}

// Java: TikaCLITest#testListSupportedTypes
#[test]
fn test_list_supported_types() {
    let content = get_param_out_content(&["--list-supported-types", &resource("alice.cli.test")]);
    assert!(content.contains("supertype: application/octet-stream"));
}

macro_rules! unpack_tests {
    ($($name:ident => $java:literal),* $(,)?) => {$(
        #[doc = concat!("Java: TikaCLITest#", $java)]
        #[test]
        #[ignore = "-z/-Z (extract, unpack) need Tika Pipes, not ported yet"]
        fn $name() {}
    )*};
}

// Java: TikaCLITest#testExtractSimple, testExtractAbsolute,
// testExtractRelative, testExtractOverlapping, testExtract0x00,
// testExtractTgz, testZipWithSubdirs, testExtractInlineImages,
// testShallowOutputHasNoStrays, testExtractDirOption,
// testDefaultIsALooseFrictionlessPackage, testManifestListsRmetaJson,
// testManifestIsValidFrictionless, testZippedModeWritesOnePackageZip,
// testRegularFormatIsTheFlatLayout, testRegularZippedWritesOneFlatZip,
// testFrictionlessIncludeMetadata, testConfigFileUnpackConfigIsHonoured
unpack_tests! {
    test_extract_simple => "testExtractSimple",
    test_extract_absolute => "testExtractAbsolute",
    test_extract_relative => "testExtractRelative",
    test_extract_overlapping => "testExtractOverlapping",
    test_extract0x00 => "testExtract0x00",
    test_extract_tgz => "testExtractTgz",
    test_zip_with_subdirs => "testZipWithSubdirs",
    test_extract_inline_images => "testExtractInlineImages",
    test_shallow_output_has_no_strays => "testShallowOutputHasNoStrays",
    test_extract_dir_option => "testExtractDirOption",
    test_default_is_a_loose_frictionless_package => "testDefaultIsALooseFrictionlessPackage",
    test_manifest_lists_rmeta_json => "testManifestListsRmetaJson",
    test_manifest_is_valid_frictionless => "testManifestIsValidFrictionless",
    test_zipped_mode_writes_one_package_zip => "testZippedModeWritesOnePackageZip",
    test_regular_format_is_the_flat_layout => "testRegularFormatIsTheFlatLayout",
    test_regular_zipped_writes_one_flat_zip => "testRegularZippedWritesOneFlatZip",
    test_frictionless_include_metadata => "testFrictionlessIncludeMetadata",
    test_config_file_unpack_config_is_honoured => "testConfigFileUnpackConfigIsHonoured",
}

// Java: TikaCLITest#testMultiValuedMetadata
#[test]
#[ignore = "needs the iWork parser, not ported yet"]
fn test_multi_valued_metadata() {}

// Java: TikaCLITest#testDefaultConfigException
#[test]
#[ignore = "needs the XML parser, not ported yet (bad_xml.xml must fail)"]
fn test_default_config_exception() {}

// Java: TikaCLITest#testConfig
#[test]
fn test_config() {
    // Java parses with the configured parsers; --config is not ported
    let config = format!(
        "--config={}",
        tika_golden::tika_src()
            .join("tika-app/src/test/resources/configs/tika-config1.json")
            .display()
    );
    let e = error(&[&config, "-x", &resource("bad_xml.xml")]);
    assert!(
        e.starts_with("java.lang.UnsupportedOperationException: --config"),
        "{e}"
    );
}

// Java: TikaCLITest#testJsonRecursiveMetadataParserMetadataOnly
#[test]
#[ignore = "needs the OOXML parser, not ported yet"]
fn test_json_recursive_metadata_parser_metadata_only() {}

// Java: TikaCLITest#testJsonRecursiveMetadataParserDefault
#[test]
#[ignore = "needs the OOXML parser, not ported yet"]
fn test_json_recursive_metadata_parser_default() {}

// Java: TikaCLITest#testJsonRecursiveMetadataParserText
#[test]
#[ignore = "needs the OOXML parser, not ported yet"]
fn test_json_recursive_metadata_parser_text() {}

// Java: TikaCLITest#testDigestInJson
#[test]
#[ignore = "needs the OOXML parser, not ported yet (embedded digests)"]
fn test_digest_in_json() {}

// Java: TikaCLITest#testConfigSerializationStaticAndCurrent
#[test]
#[ignore = "@Disabled in Java (until serialization is re-implemented)"]
fn test_config_serialization_static_and_current() {}

// Java: TikaCLITest#testConfigSerializationCustomMinimal
#[test]
#[ignore = "@Disabled in Java (until serialization is re-implemented)"]
fn test_config_serialization_custom_minimal() {}

// Java: TikaCLITest#testConfigSerializationCustomStatic
#[test]
#[ignore = "@Disabled in Java (until serialization is re-implemented)"]
fn test_config_serialization_custom_static() {}

// Java: TikaCLITest#testListDetectors
#[test]
fn test_list_detectors() {
    let content = get_param_out_content(&["--list-detector"]);
    assert!(content.contains("org.apache.tika.detect.DefaultDetector"));
    let content = get_param_out_content(&["--list-detectors"]);
    assert!(content.contains("org.apache.tika.detect.DefaultDetector"));
}

// Java: TikaCLITest#testListParserDetailApt
#[test]
#[ignore = "needs parsers that are not ported yet (an ODF type in the list)"]
fn test_list_parser_detail_apt() {
    let content = get_param_out_content(&["--list-parser-detail-apt"]);
    assert!(content.contains("application/vnd.oasis.opendocument.text-web"));
}

// Java: TikaCLITest#testSupportedFormatsPartialIsCurrent
#[test]
#[ignore = "--list-parser-details-adoc (SupportedFormatsAdoc) is not ported"]
fn test_supported_formats_partial_is_current() {}

// Java: TikaCLITest#testConvertConfigXmlToJson
#[test]
#[ignore = "--convert-config-xml-to-json (XmlToJsonConfigConverter) is not ported"]
fn test_convert_config_xml_to_json() {}

// ---- parity with Java on blob.bin (not Java tests) ----

#[test]
fn outputs_match_java() {
    let blob = blob();
    for (args, name) in [
        (&["-d"][..], "detect"),
        (&["-t"], "text"),
        (&["-T"], "text-main"),
        (&["-A"], "text-all"),
        (&["--md"], "md"),
        (&["-x"], "xml"),
        (&["-h"], "html"),
        (&["-m"], "metadata"),
        (&["-j"], "json"),
        (&["-x", "-r"], "xml-pretty"),
        (&["-j", "-r"], "json-pretty"),
        (&["-m", "--digest=md5"], "metadata-digest-md5"),
        (&["-j", "--digest=sha256"], "json-digest-sha256"),
    ] {
        let mut a = args.to_vec();
        a.push(&blob);
        assert_eq!(java_out(name), get_param_out_content(&a), "{args:?}");
    }
    // the default is markdown, and nothing prints for an empty body
    assert_eq!(java_out("md"), get_param_out_content(&[&blob]));
}

#[test]
fn pretty_html_with_an_empty_title_fails_as_java() {
    // ExpandedTitleContentHandler writes an empty string, which the indenting
    // serializer buffers as a NUL (Java: a TaggedSAXException wrapping this)
    let (out, result) = run(&["-h", "-r", &blob()]);
    assert_eq!(java_out("html-pretty"), out);
    assert_eq!(
        "org.xml.sax.SAXException: An invalid XML character (Unicode: 0x0) was found in the \
         node's character data content.",
        result.unwrap_err().java_to_string()
    );
}

#[test]
fn recursive_json_matches_java() {
    let blob = blob();
    for (args, name) in [
        (&["-J"][..], "json-recursive"),
        (&["-J", "-t"], "json-recursive-text"),
        (&["-J", "-r"], "json-recursive-pretty"),
        (&["-J", "-m"], "json-recursive-metadata"),
        (&["-J", "-h"], "json-recursive-html"),
    ] {
        let mut a = args.to_vec();
        a.push(&blob);
        assert_eq!(
            mask_parse_time(&java_out(name)),
            mask_parse_time(&get_param_out_content(&a)),
            "{args:?}"
        );
    }
}

#[test]
fn stdin_matches_java() {
    let bytes = std::fs::read(blob()).unwrap();
    let (out, result) = run_with_stdin(&["-m", "-"], bytes.clone());
    result.unwrap();
    assert_eq!(java_out("stdin-metadata"), String::from_utf8(out).unwrap());
    // no file argument: standard input
    let (out, result) = run_with_stdin(&[], bytes);
    result.unwrap();
    assert_eq!(java_out("md"), String::from_utf8(out).unwrap());
}

#[test]
fn list_commands_match_java() {
    assert_eq!(
        java_out("list-met-models"),
        get_param_out_content(&["--list-met-models"])
    );
    // the fixture leaves out the `parser:` lines (Java names its parsers)
    let types = get_param_out_content(&["--list-supported-types"]);
    let without_parsers: String = types
        .split_inclusive('\n')
        .filter(|l| !l.starts_with("  parser:"))
        .collect();
    assert_eq!(java_out("list-supported-types"), without_parsers);
    assert_eq!(
        2,
        types
            .matches("  parser:    org.apache.tika.parser.csv.TextAndCSVParser\n")
            .count(),
        "text/csv and text/plain"
    );
    // the container detectors ported so far
    assert_eq!(
        "org.apache.tika.detect.DefaultDetector (Composite Detector):\n\
         \x20 org.apache.tika.detect.gzip.GZipSpecializationDetector\n\
         \x20 org.apache.tika.detect.zip.DefaultZipContainerDetector\n",
        get_param_out_content(&["--list-detectors"])
    );
    assert_eq!(
        "   org.apache.tika.parser.AutoDetectParser (Composite Parser):\n\
         \x20     org.apache.tika.parser.CompositeParser (Composite Parser):\n\
         \x20        org.apache.tika.parser.DefaultParser (Composite Parser):\n\
         \x20           org.apache.tika.parser.csv.TextAndCSVParser\n\
         \x20           org.apache.tika.parser.html.JSoupParser\n\
         \x20           org.apache.tika.parser.markdown.MarkdownParser\n\
         \x20           org.apache.tika.parser.pkg.CompressorParser\n\
         \x20           org.apache.tika.parser.pkg.PackageParser\n\
         \x20           org.apache.tika.parser.subtitle.SubtitleParser\n\
         \x20           org.apache.tika.parser.tmx.TMXParser\n\
         \x20           org.apache.tika.parser.xliff.XLIFF12Parser\n\
         \x20           org.apache.tika.parser.xliff.XLZParser\n\
         \x20           org.apache.tika.parser.xml.DcXMLParser\n\
         \x20           org.apache.tika.parser.xml.FictionBookParser\n",
        get_param_out_content(&["--list-parsers"])
    );
}

#[test]
fn errors_match_java() {
    let blob = blob();
    for (args, expected) in [
        (
            &["-s"][..],
            "java.lang.IllegalArgumentException: Unknown option '-s'. Run with --help for the \
             full option list.",
        ),
        (
            &["-input"],
            "java.lang.IllegalArgumentException: Unknown option '-input'. Long-form flags \
             require two dashes (try '--input' instead of '-input'). Run with --help for the \
             full option list.",
        ),
        (
            &["--digest=bogus"],
            "java.lang.IllegalArgumentException: No enum constant \
             org.apache.tika.digest.DigestDef.Algorithm.BOGUS",
        ),
        (
            &["--maxEmbeddedDepth=x"],
            "java.lang.NumberFormatException: For input string: \"x\"",
        ),
        (
            &["--encoding=bogus", "-t"],
            "java.io.UnsupportedEncodingException: bogus",
        ),
        (
            &["--digest=sha3_256", "-m"],
            "java.lang.UnsupportedOperationException: CommonsDigester does not support \
             SHA3_256. Use BouncyCastleDigester instead.",
        ),
    ] {
        let mut a = args.to_vec();
        a.push(&blob);
        assert_eq!(expected, error(&a), "{args:?}");
    }
    assert_eq!(
        "java.net.MalformedURLException: unknown protocol: nosuchscheme",
        error(&["-t", "nosuchscheme:foo"])
    );
    assert_eq!(
        "java.net.MalformedURLException: no protocol: missing.txt",
        error(&["-t", "missing.txt"])
    );
}

#[test]
fn empty_file_writes_metadata_then_fails() {
    let dir = std::env::temp_dir().join(format!("tika-cli-empty-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let empty = dir.join("empty.bin");
    std::fs::write(&empty, b"").unwrap();
    let empty = empty.to_string_lossy().into_owned();

    let (out, result) = run(&["-m", &empty]);
    assert_eq!(
        "org.apache.tika.exception.ZeroByteFileException: InputStream must have > 0 bytes",
        result.unwrap_err().java_to_string()
    );
    assert_eq!(
        "Content-Length: 0\nContent-Type: application/octet-stream\n\
         tk:content-type-magic-detected: application/octet-stream\ntk:resource-name: empty.bin\n",
        out
    );
    let (out, result) = run(&["-J", &empty]);
    assert!(result.is_err());
    assert!(out.contains("\"tk:exception:container-exception\":\"org.apache.tika.exception.ZeroByteFileException: InputStream must have > 0 bytes"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn help_and_version() {
    let help = get_param_out_content(&["--help"]);
    assert!(help.starts_with("usage: tika-rs [option...] [file...]\n"));
    assert!(help.contains("(default: 3600000)"));
    // --help wins over everything else, and nothing is parsed
    assert_eq!(
        help,
        get_param_out_content(&["-x", "nosuchscheme:foo", "-?"])
    );
    let version = get_param_out_content(&["--version"]);
    assert_eq!(
        format!("tika-rs {}\n\n", env!("CARGO_PKG_VERSION")),
        version
    );
}

#[test]
fn unported_modes_say_so() {
    let blob = blob();
    for args in [
        &["-y", &blob][..],
        &["-f", &blob],
        &["-z", &blob],
        &["-a"],
        &["--list-parser-details-adoc"],
        &["-g"],
    ] {
        let e = error(args);
        assert!(
            e.starts_with("java.lang.UnsupportedOperationException: "),
            "{args:?}: {e}"
        );
    }
}
