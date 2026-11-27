// SPDX-License-Identifier: Apache-2.0

//! Port of `metadata/PropertyTest.java` and `metadata/PropertyReservedNameTest.java`.

mod common;

use common::{panic_msg, unique};
use tika_core::metadata::{Metadata, Property, PropertyType, ValueType, tika_core_properties};

// ---- PropertyTest ----

// Java: PropertyTest#testFactoryRegistrationIsFirstWins
#[test]
fn test_factory_registration_is_first_wins() {
    let name = format!("prop-test:collide-{}", unique());
    let first = Property::internal_text(&name);
    let second = Property::internal_integer(&name);
    assert!(first.same(&Property::get(&name).unwrap()));
    assert_eq!(ValueType::Text, Property::get(&name).unwrap().value_type());
    assert_eq!(ValueType::Integer, second.value_type());
}

// Java: PropertyTest#testShapeMismatchedCollisionStillFirstWins
#[test]
fn test_shape_mismatched_collision_still_first_wins() {
    let name = format!("prop-test:shape-mismatch-{}", unique());
    let first = Property::internal_text(&name);
    let second = Property::internal_date_bag(&name);
    assert!(first.same(&Property::get(&name).unwrap()));
    assert_eq!(
        PropertyType::Simple,
        Property::get(&name).unwrap().property_type()
    );
    assert_eq!(PropertyType::Bag, second.property_type());
}

// Java: PropertyTest#testSameShapeReregistrationStaysQuietAndFirstWins
#[test]
fn test_same_shape_reregistration_stays_quiet_and_first_wins() {
    let name = format!("prop-test:same-shape-{}", unique());
    let first = Property::internal_text(&name);
    let second = Property::internal_text(&name);
    assert!(first.same(&Property::get(&name).unwrap()));
    assert!(!first.same(&second));
}

// Java: PropertyTest#testUnregisteredPropertyIsFunctionalButNotInRegistry
#[test]
fn test_unregistered_property_is_functional_but_not_in_registry() {
    let name = format!("prop-test:unregistered-{}", unique());
    assert!(Property::get(&name).is_none());
    let minted =
        Property::mint_unregistered(&name, false, PropertyType::Simple, ValueType::Text, None);
    assert_eq!(name, minted.name());
    assert_eq!(PropertyType::Simple, minted.property_type());
    assert_eq!(ValueType::Text, minted.value_type());
    assert!(!minted.is_internal());
    assert!(minted.is_external());
    assert!(minted.same(minted.primary_property()));
    assert!(Property::get(&name).is_none());
    assert!(
        !Property::get_properties("prop-test")
            .iter()
            .any(|p| p.same(&minted))
    );
}

// Java: PropertyTest#testUnregisteredPropertyDoesNotBlockOrGetBlockedByFactoryRegistration
#[test]
fn test_unregistered_property_does_not_block_or_get_blocked_by_factory_registration() {
    let name = format!("prop-test:coexist-{}", unique());
    let minted =
        Property::mint_unregistered(&name, true, PropertyType::Simple, ValueType::Text, None);
    assert!(Property::get(&name).is_none());
    let registered = Property::internal_text(&name);
    assert!(registered.same(&Property::get(&name).unwrap()));
    assert!(!minted.same(&registered));
}

// Java: PropertyTest#testUnregisteredPropertyWithChoicesAndBagType
#[test]
fn test_unregistered_property_with_choices_and_bag_type() {
    let name = format!("prop-test:bag-{}", unique());
    let minted = Property::mint_unregistered(
        &name,
        true,
        PropertyType::Bag,
        ValueType::ClosedChoice,
        Some(&["a", "b"]),
    );
    assert_eq!(PropertyType::Bag, minted.property_type());
    assert!(minted.is_multi_value_permitted());
    assert!(minted.choices().unwrap().contains("a"));
    assert!(Property::get(&name).is_none());
}

// ---- PropertyReservedNameTest ----

type Factory = fn(&str) -> Property;

fn public_factories() -> Vec<(&'static str, Factory)> {
    vec![
        ("internalBoolean", Property::internal_boolean),
        ("internalClosedChoice", |n| {
            Property::internal_closed_choice(n, &["a", "b"])
        }),
        ("internalDate", Property::internal_date),
        ("internalDateBag", Property::internal_date_bag),
        ("internalInteger", Property::internal_integer),
        (
            "internalIntegerSequence",
            Property::internal_integer_sequence,
        ),
        ("internalRational", Property::internal_rational),
        ("internalOpenChoice", |n| {
            Property::internal_open_choice(n, &["a", "b"])
        }),
        ("internalReal", Property::internal_real),
        ("internalText", Property::internal_text),
        ("internalTextBag", Property::internal_text_bag),
        ("internalURI", Property::internal_uri),
        ("externalClosedChoice", |n| {
            Property::external_closed_choice(n, &["a", "b"])
        }),
        ("externalOpenChoice", |n| {
            Property::external_open_choice(n, &["a", "b"])
        }),
        ("externalDate", Property::external_date),
        ("externalReal", Property::external_real),
        ("externalRealSeq", Property::external_real_seq),
        ("externalInteger", Property::external_integer),
        ("externalBoolean", Property::external_boolean),
        ("externalBooleanSeq", Property::external_boolean_seq),
        ("externalText", Property::external_text),
        ("externalTextBag", Property::external_text_bag),
    ]
}

// Java: PropertyReservedNameTest#testAllPublicFactoriesRejectTkPrefix
#[test]
fn test_all_public_factories_reject_tk_prefix() {
    for (label, f) in public_factories() {
        let name = format!("tk:prop-test-reserved-{label}-{}", unique());
        let msg = panic_msg(|| f(&name));
        assert!(msg.contains("reserved Tika-native"), "{label}: {msg}");
    }
}

// Java: PropertyReservedNameTest#testAllPublicFactoriesRejectLegacyXTikaPrefix
#[test]
fn test_all_public_factories_reject_legacy_x_tika_prefix() {
    for (label, f) in public_factories() {
        let name = format!("X-TIKA:prop-test-reserved-{label}-{}", unique());
        let msg = panic_msg(|| f(&name));
        assert!(msg.contains("reserved Tika-native"), "{label}: {msg}");
    }
}

// Java: PropertyReservedNameTest#testAllPublicFactoriesStillWorkForNonReservedNames
#[test]
fn test_all_public_factories_still_work_for_non_reserved_names() {
    for (label, f) in public_factories() {
        let name = format!("prop-test:reserved-ok-{label}-{}", unique());
        let p = f(&name);
        assert_eq!(name, p.name(), "{label}");
        assert!(p.same(&Property::get(&name).unwrap()), "{label}");
    }
}

// Java: PropertyReservedNameTest#testReservedFactoryRegistersAndResolvesViaPropertyGet
#[test]
fn test_reserved_factory_registers_and_resolves_via_property_get() {
    let name = format!("tk:prop-test-curated-{}", unique());
    let p = Property::reserved_internal_text(&name);
    assert!(p.same(&Property::get(&name).unwrap()));
}

// Java: PropertyReservedNameTest#testReservedFactoryRejectsNonReservedName
#[test]
fn test_reserved_factory_rejects_non_reserved_name() {
    let name = format!("prop-test:not-reserved-{}", unique());
    let msg = panic_msg(|| Property::reserved_internal_text(&name));
    assert!(msg.contains("is not in the reserved"), "{msg}");
}

// Java: PropertyReservedNameTest#testDigestPropertyProducesUsableRegisteredProperty
#[test]
fn test_digest_property_produces_usable_registered_property() {
    let suffix = format!("SHA256-{}", unique());
    let p = tika_core_properties::digest_property(&suffix);
    assert_eq!(format!("tk:digest:{suffix}"), p.name());
    assert!(p.same(&Property::get(p.name()).unwrap()));
    let mut metadata = Metadata::new();
    metadata.set(&p, "abc123");
    assert_eq!(Some("abc123"), metadata.get(p.name()));
}

// Java: PropertyReservedNameTest#testDigestPropertyRejectsBlankOrNullSuffix
// (null has no Rust equivalent; "" and blank are covered)
#[test]
fn test_digest_property_rejects_blank_or_null_suffix() {
    panic_msg(|| tika_core_properties::digest_property(""));
    panic_msg(|| tika_core_properties::digest_property("   "));
}

// Java: PropertyReservedNameTest#testDigestPropertyRejectsWhitespaceInSuffix
#[test]
fn test_digest_property_rejects_whitespace_in_suffix() {
    let msg = panic_msg(|| tika_core_properties::digest_property("SHA 256"));
    assert!(msg.contains("whitespace"), "{msg}");
}

// Java: PropertyReservedNameTest#testDigestPropertyAllowsColonSeparatedEncodingSuffix
#[test]
fn test_digest_property_allows_colon_separated_encoding_suffix() {
    let suffix = format!("SHA256:BASE32-{}", unique());
    let p = tika_core_properties::digest_property(&suffix);
    assert_eq!(format!("tk:digest:{suffix}"), p.name());
}

// Java: PropertyReservedNameTest#testMintUnregisteredPathUnaffectedByReservedNameChecks
#[test]
fn test_mint_unregistered_path_unaffected_by_reserved_name_checks() {
    let name = format!("tk:prop-test-unregistered-{}", unique());
    let p = Property::mint_unregistered(&name, true, PropertyType::Simple, ValueType::Text, None);
    assert_eq!(name, p.name());
    assert!(Property::get(&name).is_none());
}

// ---- not in Java tests: composite rules and built-in registration ----

#[test]
fn composite_rejects_nested_composite() {
    let a = Property::internal_text(&format!("prop-test:comp-a-{}", unique()));
    let c = Property::composite(&a, &[]);
    assert_eq!(PropertyType::Composite, c.property_type());
    assert_eq!(ValueType::Property, c.value_type());
    let msg = panic_msg(|| Property::composite(&c, &[]));
    assert!(
        msg.contains("Composite Properties must not include"),
        "{msg}"
    );
}

#[test]
fn builtin_constants_are_registered_before_first_use() {
    // Nothing in this test touches the static first: lookup alone must find it.
    let p = Property::get("tk:resource-name").expect("tk:resource-name registered");
    assert_eq!(ValueType::Text, p.value_type());
    assert!(Property::get("meta:keyword").is_some());
    assert!(
        Property::get_properties("dc")
            .iter()
            .any(|p| p.name() == "dc:title")
    );
}
