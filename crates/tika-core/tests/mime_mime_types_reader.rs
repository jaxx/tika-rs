// SPDX-License-Identifier: Apache-2.0

//! Port of `MimeTypesReaderTest`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tika_core::detect::Detector;
use tika_core::io::TikaInputStream;
use tika_core::metadata::{Metadata, tika_core_properties};
use tika_core::mime::{
    APPLICATION_ZIP, MediaType, MimeType, MimeTypes, MimeTypesFactory, TIKA_MIMETYPES_XML,
};
use tika_core::parser::ParseContext;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mime")
        .join(name)
}

fn types() -> &'static MimeTypes {
    MimeTypes::get_default_mime_types()
}

/// The default types plus the test class path's `custom-mimetypes.xml`,
/// which Java's default loader picks up.
fn types_with_custom() -> MimeTypes {
    let custom = std::fs::read(fixture("custom-mimetypes.xml")).unwrap();
    MimeTypesFactory::create_from([TIKA_MIMETYPES_XML.as_bytes(), &custom]).unwrap()
}

fn count_magics_of(types: &MimeTypes, name: &str) -> usize {
    types
        .magics()
        .iter()
        .filter(|m| m.get_type().to_string() == name)
        .count()
}

// Java: MimeTypesReaderTest#testHtmlMatches
#[test]
fn test_html_matches() {
    let min_matches = 10;
    let html = types().for_name("text/html").unwrap();
    assert!(html.has_magic());
    assert!(html.get_magics().len() >= min_matches);
    assert!(count_magics_of(types(), "text/html") >= min_matches);
}

// Java: MimeTypesReaderTest#testExcelMatches
#[test]
fn test_excel_matches() {
    let min_matches = 4;
    let excel = types().for_name("application/vnd.ms-excel").unwrap();
    assert!(excel.has_magic());
    assert!(excel.get_magics().len() >= min_matches);
    // Java re-checks excel.getMagics() here (sic); check the index too.
    assert!(count_magics_of(types(), "application/vnd.ms-excel") >= min_matches);
}

// Java: MimeTypesReaderTest#testReadComment
#[test]
fn test_read_comment() {
    let doc = types().for_name("application/msword").unwrap();
    assert!(!doc.get_description().is_empty());
}

// Java: MimeTypesReaderTest#testReadExtendedMetadata
#[test]
fn test_read_extended_metadata() {
    let mime = types().for_name("image/bmp").unwrap();
    assert_eq!("BMP", mime.get_acronym());
    assert_eq!("com.microsoft.bmp", mime.get_uniform_type_identifier());
    assert_eq!(
        "http://en.wikipedia.org/wiki/BMP_file_format",
        mime.get_links()[0]
    );

    let mime = types().for_name("application/xml").unwrap();
    assert_eq!("XML", mime.get_acronym());
    assert_eq!("public.xml", mime.get_uniform_type_identifier());
    assert_eq!("http://en.wikipedia.org/wiki/Xml", mime.get_links()[0]);
}

// Java: MimeTypesReaderTest#testReadParameterHierarchy
#[test]
fn test_read_parameter_hierarchy() {
    let mime_btree4 = types()
        .for_name("application/x-berkeley-db;format=btree;version=4")
        .unwrap();
    let mt_btree4 = mime_btree4.get_type().clone();

    // Canonicalised with spaces
    assert_eq!(
        "application/x-berkeley-db; format=btree; version=4",
        mime_btree4.to_string()
    );
    assert_eq!(
        "application/x-berkeley-db; format=btree; version=4",
        mt_btree4.to_string()
    );

    let registry = types().get_media_type_registry();
    // Parent has one parameter
    let mt_btree = registry.supertype(&mt_btree4).unwrap();
    assert_eq!(
        "application/x-berkeley-db; format=btree",
        mt_btree.to_string()
    );

    // Parent has several children, for versions 2 through 4
    let children = registry.child_types(&mt_btree);
    assert!(children.len() >= 3, "{children:?}");
    assert!(children.contains(&mt_btree4), "{children:?}");

    // Parent of that has none
    let mt_bd = registry.supertype(&mt_btree).unwrap();
    assert_eq!("application/x-berkeley-db", mt_bd.to_string());

    // Unknown parameters: the parent is the non-parameter version
    let mt_alt = MediaType::application("x-berkeley-db; format=unknown; version=42").unwrap();
    let mt_alt_p = registry.supertype(&mt_alt).unwrap();
    assert_eq!("application/x-berkeley-db", mt_alt_p.to_string());
}

// Java: MimeTypesReaderTest#test3MFNameAndSupertype
#[test]
fn test3_mf_name_and_supertype() {
    let three_mf = MediaType::parse("model/3mf").unwrap();
    let mime = types()
        .for_name("application/vnd.ms-package.3dmanufacturing-3dmodel+xml")
        .unwrap();
    assert_eq!(&three_mf, mime.get_type());
    let registry = types().get_media_type_registry();
    assert_eq!(Some(APPLICATION_ZIP.clone()), registry.supertype(&three_mf));
}

// Java: MimeTypesReaderTest#testCustomMimeTypes
#[test]
fn test_custom_mime_types() {
    let types = types_with_custom();
    let hw = types.for_name("hello/world").unwrap();
    let hwf = types.for_name("hello/world-file").unwrap();
    let hxw = types.for_name("hello/x-world-hello").unwrap();

    // The parent has no comments, globs, magic etc
    assert_eq!("", hw.get_description());
    assert_eq!("", hw.get_extension());
    assert_eq!(0, hw.get_extensions().len());
    assert_eq!(0, hw.get_magics().len());

    // The file one does
    assert_eq!("A \"Hello World\" file", hwf.get_description());
    assert_eq!(".hello.world", hwf.get_extension());
    assert_eq!(1, hwf.get_magics().len());

    // The alternate one has most
    assert_eq!("", hxw.get_description());
    assert_eq!(".x-hello-world", hxw.get_extension());
    assert_eq!(1, hxw.get_magics().len());

    // Check that we can correct detect with the file one: by name
    assert_eq!(hwf.to_string(), detect_name(&types, "test.hello.world"));
    assert_eq!(hxw.to_string(), detect_name(&types, "test.x-hello-world"));
    // By contents - picks the x one as that sorts later
    assert_eq!(hxw.to_string(), type_as_string(&types, "Hello, World!"));
}

// Java: MimeTypesReaderTest#testGetExtensionForPowerPoint
#[test]
fn test_get_extension_for_power_point() {
    let mt = types().for_name("application/vnd.ms-powerpoint").unwrap();
    assert_eq!(".ppt", mt.get_extension());
    assert_eq!(".ppt", mt.get_extensions()[0]);
}

// Java: MimeTypesReaderTest#testGetExtensionForJavaScript
#[test]
fn test_get_extension_for_java_script() {
    let mt = types().for_name("text/javascript").unwrap();
    assert_eq!(".js", mt.get_extension());
    assert_eq!(vec![".js", ".mjs"], mt.get_extensions());
}

// Java: MimeTypesReaderTest#testMSAccessByName
#[test]
fn test_ms_access_by_name() {
    let result = types().get_mime_type("testfile1.accdb");
    assert_eq!("application/x-msaccess", result.get_type().to_string());
}

// Java: MimeTypesReaderTest#testZipXFiles
#[test]
fn test_zip_x_files() {
    let result = types().get_mime_type("testfile1.zipx");
    assert_eq!("application/zip", result.get_type().to_string());
}

// Java: MimeTypesReaderTest#testGetAliasForJavaScript
#[test]
fn test_get_alias_for_java_script() {
    let mt = types().for_name("text/javascript").unwrap();
    let aliases: BTreeSet<String> = types()
        .get_media_type_registry()
        .aliases(mt.get_type())
        .iter()
        .map(MediaType::to_string)
        .collect();
    assert_eq!(
        BTreeSet::from([
            "application/javascript".to_string(),
            "application/x-javascript".to_string()
        ]),
        aliases
    );
}

// Java: MimeTypesReaderTest#testGetRegisteredMimesWithParameters
#[test]
fn test_get_registered_mimes_with_parameters() {
    // Media Type always keeps details / parameters
    let name = "application/xml; charset=UTF-8";
    assert_eq!(name, MediaType::parse(name).unwrap().to_string());

    // Mime type loses details not in the file
    let mime = types().get_registered_mime_type(name).unwrap().unwrap();
    assert_eq!("application/xml", mime.to_string());
    assert_eq!(".xml", mime.get_extension());

    // But on well-known parameters stays
    let name = "application/dita+xml; format=map";
    assert_eq!(name, MediaType::parse(name).unwrap().to_string());
    let mime = types().get_registered_mime_type(name).unwrap().unwrap();
    assert_eq!(name, mime.to_string());
    assert_eq!(".ditamap", mime.get_extension());
}

// Java: MimeTypesReaderTest#testMultiThreaded
#[test]
fn test_multi_threaded() {
    let types = types();
    let writer = std::thread::spawn(move || {
        for i in 0..500 {
            types.for_name(&format!("abc{i}/abc")).unwrap();
        }
    });
    for _ in 0..500 {
        types.get_media_type_registry().aliases(&APPLICATION_ZIP);
    }
    writer.join().unwrap();
}

fn load_custom(name: &str) -> MimeTypes {
    MimeTypesFactory::create_with_custom("tika-mimetypes.xml", Some(&fixture(name))).unwrap()
}

// Java: MimeTypesReaderTest#testBadMinShouldMatch1
#[test]
#[should_panic(expected = "min (5) cannot be > clauses.size (4)")]
fn test_bad_min_should_match1() {
    load_custom("custom-mimetypes-badMinShouldMatch1.xml");
}

// Java: MimeTypesReaderTest#testBadMinShouldMatch2
#[test]
#[should_panic(expected = "min cannot be <= 0: -1")]
fn test_bad_min_should_match2() {
    load_custom("custom-mimetypes-badMinShouldMatch2.xml");
}

// Java: MimeTypesReaderTest#testBadMinShouldMatch3 (Java's
// NumberFormatException is an IllegalArgumentException)
#[test]
#[should_panic(expected = "For input string: \"needsToBeAnInteger!\"")]
fn test_bad_min_should_match3() {
    load_custom("custom-mimetypes-badMinShouldMatch3.xml");
}

// Java: MimeTypesReaderTest#testBadMinShouldMatch4
#[test]
#[should_panic(expected = "clauses must be not null with size > 0")]
fn test_bad_min_should_match4() {
    load_custom("custom-mimetypes-badMinShouldMatch4.xml");
}

// Java: MimeTypesReaderTest#testDuplicateDefinitionFailsLoad
#[test]
fn test_duplicate_definition_fails_load() {
    let dup = "<mime-info><mime-type type=\"application/x-dup\"><glob pattern=\"*.dup\"/>\
               </mime-type><mime-type type=\"application/x-dup\"/></mime-info>";
    let e = MimeTypesFactory::create_from([dup.as_bytes()]).unwrap_err();
    assert_eq!(
        "org.apache.tika.mime.MimeTypeException",
        e.java_class_name()
    );
    assert_eq!("Invalid type configuration", e.to_string());
    let cause = std::error::Error::source(&e).unwrap().to_string();
    assert!(cause.contains("application/x-dup"), "{cause}");

    // a second definition through an alias is the same type
    let via_alias = "<mime-info><mime-type type=\"application/x-dup\">\
                     <alias type=\"application/x-dup-alias\"/></mime-type>\
                     <mime-type type=\"application/x-dup-alias\"/></mime-info>";
    let e = MimeTypesFactory::create_from([via_alias.as_bytes()]).unwrap_err();
    assert_eq!(
        "org.apache.tika.mime.MimeTypeException",
        e.java_class_name()
    );
}

// Java: MimeTypesReaderTest#testLaterFileMayExtendType
#[test]
fn test_later_file_may_extend_type() {
    let core = "<mime-info><mime-type type=\"application/x-dup\"><glob pattern=\"*.dup\"/>\
                </mime-type></mime-info>";
    let custom = "<mime-info><mime-type type=\"application/x-dup\"><glob pattern=\"*.dup2\"/>\
                  </mime-type></mime-info>";
    let types = MimeTypesFactory::create_from([core.as_bytes(), custom.as_bytes()]).unwrap();
    assert_eq!(
        vec![".dup", ".dup2"],
        types
            .for_name("application/x-dup")
            .unwrap()
            .get_extensions()
    );
}

// Java: MimeTypesReaderTest#testDefaultMimeTypesHaveNoDuplicates
#[test]
fn test_default_mime_types_have_no_duplicates() {
    MimeTypesFactory::create_resource("tika-mimetypes.xml").unwrap();
}

#[test]
fn malformed_xml_is_invalid_type_configuration() {
    for xml in [
        "",
        "<mime-info>",
        "<mime-info></mime-type>",
        "<mime-info/><x/>",
        "text<mime-info/>",
        "<mime-info>&nbsp;</mime-info>",
    ] {
        let e = MimeTypesFactory::create_from([xml.as_bytes()]).unwrap_err();
        assert_eq!("Invalid type configuration", e.to_string(), "{xml:?}");
        assert!(e.is_tika_exception());
    }
}

#[test]
fn reader_details() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE mime-info>
<mime-info>
  <mime-type type="x/a" interpreted="true">
    <_comment>  A &amp; <![CDATA[<B>]]> &#x43;  </_comment>
    <acronym> AB </acronym>
    <glob pattern="*.a"/>
    <glob pattern="a\.[0-9]+" isregex="TRUE"/>
    <root-XML namespaceURI="urn:a" localName="a"/>
    <magic>
      <match value="AB" type="string" offset="0">
        <match value="C" offset="2"/>
        <match value="D" offset="2"/>
      </match>
      <match value="Z" offset="0"/>
    </magic>
    <magic priority="70">
      <match value="Q" offset="0"/>
    </magic>
  </mime-type>
  <mime-type type="x/b">
    <sub-class-of type="x/a"/>
    <alias type="x/b-alias"/>
  </mime-type>
</mime-info>"#;
    let types = MimeTypesFactory::create_from([xml.as_bytes()]).unwrap();
    let a = types.for_name("x/a").unwrap();
    assert_eq!("A & <B> C", a.get_description());
    assert_eq!("AB", a.get_acronym());
    assert!(a.is_interpreted());
    assert_eq!(vec![".a"], a.get_extensions());
    assert_eq!(&a, &types.get_mime_type("a.17"));
    assert_eq!(&a, &types.get_mime_type("X.A"));
    assert!(a.matches_xml(Some("urn:a"), Some("a")));

    let magics: Vec<String> = a.get_magics().iter().map(|m| m.to_string()).collect();
    assert_eq!(
        vec![
            "[50/and[x/a string 0 AB null, or[x/a string 2 C null, x/a string 2 D null]]]",
            "[50/x/a string 0 Z null]",
            "[70/x/a string 0 Q null]",
        ],
        magics
    );
    assert!(a.matches(b"ABD"));
    assert!(!a.matches(b"ABE"));
    // Sorted: priority first.
    assert_eq!(70, types.magics()[0].get_priority());

    let b = types.for_name("x/b-alias").unwrap();
    assert_eq!("x/b", b.to_string());
    let registry = types.get_media_type_registry();
    assert!(registry.is_specialization_of(b.get_type(), a.get_type()));
    assert_eq!(MimeType::new(MediaType::parse("x/b").unwrap()), *b);
}

/// `mimeTypes.detect(null, metadata)` with a resource name.
fn detect_name(types: &MimeTypes, name: &str) -> String {
    let mut m = Metadata::new();
    m.add(&tika_core_properties::RESOURCE_NAME_KEY, name);
    types
        .detect(None, &mut m, &ParseContext::new())
        .unwrap()
        .to_string()
}

/// `getTypeAsString`: detection on the UTF-8 bytes of `text`.
fn type_as_string(types: &MimeTypes, text: &str) -> String {
    let mut tis = TikaInputStream::from_bytes(text.as_bytes().to_vec());
    types
        .detect(Some(&mut tis), &mut Metadata::new(), &ParseContext::new())
        .unwrap()
        .to_string()
}

// Java: MimeTypesReaderTest#testExternalMimeTypes
#[test]
fn test_external_mime_types() {
    let types = load_custom("external-mimetypes.xml");
    assert_eq!(
        "external/mime-type",
        detect_name(&types, "test.external.mime.type")
    );
}

// Java: MimeTypesReaderTest#testMinShouldMatch
#[test]
fn test_min_should_match() {
    let types = load_custom("custom-mimetypes-minShouldMatch.xml");
    //matches one
    assert_eq!(
        "hello/world-min-file",
        type_as_string(&types, "Hello World!")
    );
    //matches two
    assert_eq!(
        "hello/world-min-file",
        type_as_string(&types, "Hello Welt!")
    );
    assert_eq!(
        "hello/world-min-file",
        type_as_string(&types, "Hallo Welt!")
    );
    //missing !
    assert_eq!("text/plain", type_as_string(&types, "Hello World"));
    //Hello requires world, welt or hallo; monde requires bonjour le
    assert_eq!("text/plain", type_as_string(&types, "Hello Monde"));
    //this matcher is treated as "or" with minshouldmatch clause
    assert_eq!(
        "hello/world-min-file",
        type_as_string(&types, "Bonjour le Monde!")
    );
}
