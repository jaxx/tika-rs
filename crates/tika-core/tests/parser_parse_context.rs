// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/parser/ParseContextTest.java`.
//! Java's resolved configs are `new Object()` instances compared by
//! identity; here they are `Arc`s compared with `Arc::ptr_eq`, and the
//! `Object`/`StringBuilder` key classes are two Rust types.

use std::sync::Arc;

use tika_core::config::{JsonConfig, TempLimits};
use tika_core::io::TempBytesBudget;
use tika_core::metadata::write_limiter::StandardMetadataLimiterFactory;
use tika_core::parser::{ParseContext, WriteLimiterFactory};

/// Stands in for `java.lang.Object`.
struct Base;
/// Stands in for `StringBuilder`.
struct Subtype;

fn same<T: ?Sized>(a: &Arc<T>, b: &Arc<dyn std::any::Any + Send + Sync>) -> bool {
    std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b))
}

// Java: ParseContextTest#testJsonConfigTrustSurvivesCopy
#[test]
fn test_json_config_trust_survives_copy() {
    let mut operator = ParseContext::new();
    operator.set_json_config_str("x", Some("{}"), true);
    let mut request = ParseContext::new();
    request.set_json_config_str("y", Some("{}"), false);
    let mut merged = ParseContext::new();
    merged.copy_from(&operator);
    merged.copy_from(&request);
    assert!(merged.get_json_config("x").unwrap().is_trusted());
    assert!(!merged.get_json_config("y").unwrap().is_trusted());
}

// Java: ParseContextTest#testCopyFromInvalidatesStaleResolvedConfigs
#[test]
fn test_copy_from_invalidates_stale_resolved_configs() {
    let mut defaults = ParseContext::new();
    defaults.set_json_config_str("my-component", Some(r#"{"value":"default"}"#), false);
    defaults.set_resolved_config("my-component", Some(Arc::new(Base)));
    let mut request = ParseContext::new();
    request.set_json_config_str("my-component", Some(r#"{"value":"override"}"#), false);
    defaults.copy_from(&request);
    assert!(
        defaults.get_resolved_config_any("my-component").is_none(),
        "copyFrom must clear stale resolvedConfig when jsonConfig is overridden"
    );
    assert_eq!(
        r#"{"value":"override"}"#,
        defaults.json_configs().get("my-component").unwrap().json()
    );
}

// Java: ParseContextTest#testCopyFromPreservesResolvedConfigsForUnrelatedKeys
#[test]
fn test_copy_from_preserves_resolved_configs_for_unrelated_keys() {
    let mut defaults = ParseContext::new();
    defaults.set_json_config_str("component-a", Some(r#"{"a":true}"#), false);
    let resolved_a = Arc::new(Base);
    defaults.set_resolved_config("component-a", Some(resolved_a.clone()));
    let mut request = ParseContext::new();
    request.set_json_config_str("component-b", Some(r#"{"b":true}"#), false);
    defaults.copy_from(&request);
    assert!(
        same(
            &resolved_a,
            &defaults.get_resolved_config_any("component-a").unwrap()
        ),
        "copyFrom must not clear resolvedConfigs for keys not overridden by source"
    );
}

// Java: ParseContextTest#testCopyFromWithSourceResolvedConfigOverrides
#[test]
fn test_copy_from_with_source_resolved_config_overrides() {
    let mut defaults = ParseContext::new();
    defaults.set_json_config_str("my-component", Some(r#"{"value":"default"}"#), false);
    defaults.set_resolved_config("my-component", Some(Arc::new(Base)));
    let mut source = ParseContext::new();
    source.set_json_config_str("my-component", Some(r#"{"value":"override"}"#), false);
    let source_resolved = Arc::new(Base);
    source.set_resolved_config("my-component", Some(source_resolved.clone()));
    defaults.copy_from(&source);
    assert!(
        same(
            &source_resolved,
            &defaults.get_resolved_config_any("my-component").unwrap()
        ),
        "copyFrom should use source's resolvedConfig when source has one"
    );
}

// Java: ParseContextTest#testResolvedConfigsAreKeyedByClassAsWellAsName
#[test]
fn test_resolved_configs_are_keyed_by_class_as_well_as_name() {
    let mut context = ParseContext::new();
    let base = Arc::new(Base);
    let subtype = Arc::new(Subtype);
    context.set_resolved_config("my-component", Some(base.clone()));
    context.set_resolved_config("my-component", Some(subtype.clone()));
    assert!(Arc::ptr_eq(
        &base,
        &context.get_resolved_config::<Base>("my-component").unwrap()
    ));
    assert!(Arc::ptr_eq(
        &subtype,
        &context
            .get_resolved_config::<Subtype>("my-component")
            .unwrap()
    ));
    assert!(context.get_resolved_config::<i32>("my-component").is_none());
    assert!(
        context.get_resolved_config_any("my-component").is_some(),
        "the name-only lookup remains a presence check"
    );
    context.set_json_config("my-component", None);
    assert!(
        context
            .get_resolved_config::<Base>("my-component")
            .is_none()
    );
    assert!(
        context
            .get_resolved_config::<Subtype>("my-component")
            .is_none()
    );
}

// Java: ParseContextTest#testCopyFromEmptySourcePreservesDefaults
#[test]
fn test_copy_from_empty_source_preserves_defaults() {
    let mut defaults = ParseContext::new();
    defaults.set_json_config_str("my-component", Some(r#"{"value":"default"}"#), false);
    let default_resolved = Arc::new(Base);
    defaults.set_resolved_config("my-component", Some(default_resolved.clone()));
    defaults.copy_from(&ParseContext::new());
    assert!(
        same(
            &default_resolved,
            &defaults.get_resolved_config_any("my-component").unwrap()
        ),
        "copyFrom with empty source must preserve existing resolvedConfigs"
    );
}

// ---- extra (not in Java) ----

#[test]
fn typed_objects_set_get_and_remove() {
    let mut context = ParseContext::new();
    assert!(context.is_empty());
    context.set(Some(TempLimits::new(10)));
    assert_eq!(10, context.get::<TempLimits>().unwrap().max_temp_bytes());
    assert_eq!(
        10,
        context.get_or(&TempLimits::new(5)).max_temp_bytes(),
        "present value wins over the default"
    );
    context.set::<TempLimits>(None);
    assert!(context.get::<TempLimits>().is_none());
    assert_eq!(7, context.get_or(&TempLimits::new(7)).max_temp_bytes());
    context.set_json_config("a", Some(JsonConfig::trusted("{}")));
    assert!(!context.is_empty());
    assert!(context.has_json_config("a"));
}

#[test]
fn copies_share_objects_and_compare_by_identity() {
    let mut a = ParseContext::new();
    let budget = Arc::new(TempBytesBudget::new(100));
    a.set_arc(Some(budget.clone()));
    let mut b = ParseContext::new();
    b.copy_from(&a);
    assert!(Arc::ptr_eq(
        &budget,
        &b.get_arc::<TempBytesBudget>().unwrap()
    ));
    assert_eq!(a, b);
    b.set_arc(Some(Arc::new(TempBytesBudget::new(100))));
    assert_ne!(a, b, "an equal but distinct object is a different context");
    assert!(a.context_type_names()[0].ends_with("TempBytesBudget"));
}

#[test]
fn new_metadata_uses_the_write_limiter_factory() {
    let mut context = ParseContext::new();
    assert!(context.new_metadata().names().next().is_none());
    let factory: WriteLimiterFactory = Arc::new(StandardMetadataLimiterFactory::default());
    context.set(Some(factory));
    let _limited = context.new_metadata();
    assert!(context.get::<WriteLimiterFactory>().is_some());
}

#[test]
fn temp_limits_context_helpers() {
    assert_eq!(TempLimits::default(), TempLimits::get(None));
    let mut context = ParseContext::new();
    TempLimits::seed_budget(Some(&mut context));
    assert!(
        context.get::<TempBytesBudget>().is_none(),
        "no limits, no budget"
    );
    context.set(Some(TempLimits::new(10)));
    assert_eq!(TempLimits::new(10), TempLimits::get(Some(&context)));
    TempLimits::seed_budget(Some(&mut context));
    let budget = context.get_arc::<TempBytesBudget>().unwrap();
    assert_eq!(10, budget.max_bytes());
    TempLimits::seed_budget(Some(&mut context));
    assert!(
        Arc::ptr_eq(&budget, &context.get_arc::<TempBytesBudget>().unwrap()),
        "an existing budget is kept"
    );
    assert!(!TempLimits::is_reached(Some(&context)));
    assert!(TempLimits::throw_if_reached(Some(&context)).is_ok());
    context.set(Some(TempLimits::new(-1)));
    context.set::<TempBytesBudget>(None);
    TempLimits::seed_budget(Some(&mut context));
    assert!(
        context.get::<TempBytesBudget>().is_none(),
        "unlimited: no budget"
    );
}
