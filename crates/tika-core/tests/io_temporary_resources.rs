// SPDX-License-Identifier: Apache-2.0

//! Port of `tika-core/src/test/java/org/apache/tika/io/TemporaryResourcesTest.java`.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::panic_msg;
use tika_core::io::TemporaryResources;

// Java: TemporaryResourcesTest#testFileDeletion
#[test]
fn test_file_deletion() {
    let temp_resources = TemporaryResources::new();
    let temp_file = temp_resources.create_temp_file("").unwrap();
    assert!(
        temp_file.exists(),
        "Temp file should exist while TempResources is used"
    );
    temp_resources.close().unwrap();
    assert!(
        !temp_file.exists(),
        "Temp file should not exist after TempResources is closed"
    );
}

// Java: TemporaryResourcesTest#testUncheckedThrowDoesNotAbandonRemainingResources
// Java's unchecked IllegalStateException is a panic here; the checked
// IOException is an `Err`. Suppressed failures are logged, not attached.
#[test]
fn test_unchecked_throw_does_not_abandon_remaining_resources() {
    let closed = Arc::new(AtomicUsize::new(0));
    let counting = || {
        let c = closed.clone();
        move || {
            c.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    };
    let tmp = TemporaryResources::new();
    tmp.add_resource(counting());
    let temp_file = tmp.create_temp_file("").unwrap();
    tmp.add_resource(|| Err(std::io::Error::other("checked")));
    tmp.add_resource(counting());
    tmp.add_resource(|| panic!("boom"));
    tmp.add_resource(counting());
    // the first failure in close order propagates
    assert_eq!("boom", panic_msg(|| tmp.close()));
    assert_eq!(
        3,
        closed.load(Ordering::SeqCst),
        "every counting resource closed, including those after the throw"
    );
    assert!(
        !temp_file.exists(),
        "the temp file registered first was still deleted"
    );
}

// ---- extra (not in Java) ----

#[test]
fn dropping_the_last_handle_closes() {
    let tmp = TemporaryResources::new();
    let f = tmp.create_temp_file(".x").unwrap();
    assert!(
        f.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("apache-tika-")
    );
    assert!(f.to_str().unwrap().ends_with(".x"));
    let clone = tmp.clone();
    drop(tmp);
    assert!(f.exists(), "a clone still holds the resources");
    drop(clone);
    assert!(!f.exists());
}
