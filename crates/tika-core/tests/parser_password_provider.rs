// SPDX-License-Identifier: Apache-2.0

//! `PasswordProvider` and `SimplePasswordProvider` (no Java tests): the
//! provider answers from the `ParseContext`, as parsers look it up.

use std::sync::Arc;

use tika_core::metadata::Metadata;
use tika_core::parser::{ParseContext, PasswordProvider, SimplePasswordProvider};

#[test]
fn simple_provider_gives_its_password_for_any_document() {
    let mut provider = SimplePasswordProvider::new("secret");
    assert_eq!(Some("secret"), provider.password());
    assert_eq!(
        Some("secret".to_string()),
        provider.get_password(&Metadata::new())
    );
    provider.set_password(None);
    assert_eq!(None, provider.get_password(&Metadata::new()));
    assert_eq!(None, SimplePasswordProvider::default().password());
}

/// A provider that looks at the metadata, as Java's interface allows.
#[derive(Debug)]
struct ByName;

impl PasswordProvider for ByName {
    fn get_password(&self, metadata: &Metadata) -> Option<String> {
        metadata.get("name").map(|n| format!("{n}-pw"))
    }
}

#[test]
fn provider_lives_in_the_context() {
    let mut context = ParseContext::new();
    context.set::<Arc<dyn PasswordProvider>>(Some(Arc::new(ByName)));
    let provider = context.get::<Arc<dyn PasswordProvider>>().unwrap();
    let mut metadata = Metadata::new();
    assert_eq!(None, provider.get_password(&metadata));
    metadata.set_str("name", "doc");
    assert_eq!(Some("doc-pw".to_string()), provider.get_password(&metadata));
}
