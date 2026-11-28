// SPDX-License-Identifier: Apache-2.0

//! `ServiceLoaderUtilsTest`.

use tika_core::utils::service_loader_utils::sort_loaded_classes;

// Java: ServiceLoaderUtilsTest#testSort
// Java sorts detector instances; their class names are what is compared
// (`EmptyDetector` and `FileCommandDetector` are not ported yet).
#[test]
fn test_sort() {
    let expected = vec![
        "org.apache.custom.detect.MyCustomDetector",
        "org.apache.tika.detect.EmptyDetector",
        "org.apache.tika.detect.FileCommandDetector",
        "org.apache.tika.detect.OverrideDetector",
        "org.apache.tika.detect.ZeroSizeFileDetector",
    ];
    // ten fixed shuffles (Java: Collections.shuffle with Random(42))
    let mut shuffled = expected.clone();
    for i in 0..10 {
        shuffled.rotate_left(i % 5);
        shuffled.swap(i % 5, (i * 3 + 1) % 5);
        sort_loaded_classes(&mut shuffled, |n| n);
        assert_eq!(expected, shuffled, "failed on iteration {i}");
    }
    // a Rust tika_* path is Tika's too; a later non-Tika name still first
    let mut mixed = vec!["tika_core::A", "zz.Custom", "org.apache.tika.B"];
    sort_loaded_classes(&mut mixed, |n| n);
    assert_eq!(
        vec!["zz.Custom", "org.apache.tika.B", "tika_core::A"],
        mixed
    );
}
