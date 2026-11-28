// SPDX-License-Identifier: Apache-2.0

//! `DefaultTranslator` and `EmptyTranslator` (no Java test class).

use std::sync::Arc;

use tika_core::error::TikaError;
use tika_core::language::translate::{DefaultTranslator, EmptyTranslator, Translator};

/// Upper-cases; available or not as asked.
struct Shouting {
    available: bool,
    name: &'static str,
}

impl Translator for Shouting {
    fn translate(&self, text: &str, _s: &str, target: &str) -> Result<Option<String>, TikaError> {
        Ok(Some(format!(
            "{}:{target}:{}",
            self.name,
            text.to_uppercase()
        )))
    }

    fn translate_to(&self, text: &str, target: &str) -> Result<Option<String>, TikaError> {
        self.translate(text, "", target)
    }

    fn is_available(&self) -> bool {
        self.available
    }

    fn class_name(&self) -> &'static str {
        self.name
    }
}

#[test]
fn the_first_available_translator_translates() {
    let none = DefaultTranslator::new();
    assert!(!none.is_available());
    assert!(none.get_translator().is_none());
    let e = none.translate("hi", "en", "fr").unwrap_err();
    assert!(e.is_tika_exception());
    assert_eq!("No translators currently available", e.to_string());

    let t = DefaultTranslator::with_translators(vec![
        Arc::new(Shouting {
            available: true,
            name: "org.apache.tika.B",
        }),
        Arc::new(Shouting {
            available: false,
            name: "com.example.A",
        }),
        Arc::new(DefaultTranslator::new()),
        Arc::new(Shouting {
            available: true,
            name: "org.apache.tika.A",
        }),
    ]);
    let names: Vec<&str> = t.get_translators().iter().map(|t| t.class_name()).collect();
    assert_eq!(
        vec![
            "com.example.A",
            "org.apache.tika.A",
            "org.apache.tika.B",
            "org.apache.tika.language.translate.DefaultTranslator"
        ],
        names
    );
    assert!(t.is_available());
    assert_eq!(
        "org.apache.tika.A",
        t.get_translator().unwrap().class_name()
    );
    assert_eq!(
        Some("org.apache.tika.A:fr:HI".to_string()),
        t.translate("hi", "en", "fr").unwrap()
    );
    assert_eq!(
        Some("org.apache.tika.A:de:HI".to_string()),
        t.translate_to("hi", "de").unwrap()
    );
}

#[test]
fn the_empty_translator_gives_nothing() {
    assert!(EmptyTranslator.is_available());
    assert_eq!(None, EmptyTranslator.translate("hi", "en", "fr").unwrap());
    assert_eq!(None, EmptyTranslator.translate_to("hi", "fr").unwrap());
    let t = DefaultTranslator::with_translators(vec![Arc::new(EmptyTranslator)]);
    assert_eq!(None, t.translate_to("hi", "fr").unwrap());
}
