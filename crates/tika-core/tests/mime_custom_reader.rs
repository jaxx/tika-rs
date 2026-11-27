// SPDX-License-Identifier: Apache-2.0

//! Port of `CustomReaderTest`: a reader extended through its hooks.

use std::collections::HashMap;
use std::path::Path;

use tika_core::error::{Result, TikaError};
use tika_core::mime::{
    Attributes, MimeType, MimeTypes, MimeTypesReader, MimeTypesReaderHooks, ReaderState,
};

/// `CustomMimeTypesReader`.
#[derive(Default)]
struct CustomHooks {
    values: HashMap<String, String>,
    ignore_patterns: Vec<String>,
}

impl MimeTypesReaderHooks for CustomHooks {
    fn start_element(
        &mut self,
        reader: &mut ReaderState<'_>,
        q_name: &str,
        _attributes: &Attributes,
    ) -> Result<()> {
        if q_name == "hello" {
            reader.characters = Some(String::new());
        }
        Ok(())
    }

    fn end_element(&mut self, reader: &mut ReaderState<'_>, q_name: &str) {
        if let Some(t) = reader.current_type().cloned()
            && q_name == "hello"
        {
            let text = reader.characters.take().unwrap();
            self.values.insert(t.to_string(), text.trim().to_string());
        }
    }

    fn handle_glob_error(
        &mut self,
        type_: &MimeType,
        pattern: &str,
        _ex: TikaError,
        _q_name: &str,
        _attributes: &Attributes,
    ) -> Result<()> {
        self.ignore_patterns.push(format!("{type_}>>{pattern}"));
        Ok(())
    }
}

fn fixture(name: &str) -> std::fs::File {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mime")
        .join(name);
    std::fs::File::open(path).unwrap()
}

// Java: CustomReaderTest#testCustomReader
#[test]
fn test_custom_reader() {
    let mut mime_types = MimeTypes::new();
    let mut reader = MimeTypesReader::with_hooks(&mut mime_types, CustomHooks::default());
    reader.read(fixture("custom-mimetypes.xml")).unwrap();
    assert_eq!("world", reader.hooks.values["hello/world-file"]);
    assert_eq!(0, reader.hooks.ignore_patterns.len());

    // Now add another resource with a conflicting glob
    reader.read(fixture("custom-mimetypes2.xml")).unwrap();
    assert_eq!("kittens", reader.hooks.values["another/world-file"]);
    let hooks = reader.hooks;

    let hello = mime_types.for_name("hello/world-file").unwrap();
    assert_eq!("A \"Hello World\" file", hello.get_description());
    let another = mime_types.for_name("another/world-file").unwrap();
    assert_eq!(1, hooks.ignore_patterns.len());
    assert_eq!(
        format!("{another}>>*{}", hello.get_extension()),
        hooks.ignore_patterns[0]
    );
    assert!(
        another.is_interpreted(),
        "Server-side script type not detected"
    );
}
