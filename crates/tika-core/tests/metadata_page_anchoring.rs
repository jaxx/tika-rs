// SPDX-License-Identifier: Apache-2.0

//! Port of `TestPageAnchoring`.

use tika_core::metadata::page_anchoring::{apply_page_metadata, apply_sheet_metadata};
use tika_core::metadata::{Metadata, office, tika_paged_text};

fn page_numbers(m: &Metadata) -> Vec<i32> {
    m.get_int_values(&tika_paged_text::PAGE_NUMBERS).unwrap()
}

// Java: TestPageAnchoring#nullPagesIsNoOp
#[test]
fn null_pages_is_no_op() {
    let mut m = Metadata::new();
    apply_page_metadata(Some(&mut m), None);
    assert_eq!(None, m.get(&tika_paged_text::PAGE_NUMBER));
    assert_eq!(None, m.get(&tika_paged_text::PAGE_NUMBERS));
}

// Java: TestPageAnchoring#nullTargetIsNoOp
#[test]
fn null_target_is_no_op() {
    apply_page_metadata(None, Some(&[1, 2]));
}

// Java: TestPageAnchoring#emptyPagesMeansUnlinked
#[test]
fn empty_pages_means_unlinked() {
    let mut m = Metadata::new();
    apply_page_metadata(Some(&mut m), Some(&[]));
    assert_eq!(vec![tika_paged_text::UNLINKED_PAGE], page_numbers(&m));
    assert_eq!(
        None,
        m.get(&tika_paged_text::PAGE_NUMBER),
        "unset when unlinked"
    );
}

// Java: TestPageAnchoring#singlePageSetsBothProperties
#[test]
fn single_page_sets_both_properties() {
    let mut m = Metadata::new();
    apply_page_metadata(Some(&mut m), Some(&[7]));
    assert_eq!(vec![7], page_numbers(&m));
    assert_eq!(Some("7"), m.get(&tika_paged_text::PAGE_NUMBER));
}

// Java: TestPageAnchoring#multiPageSetsSequenceOnly
#[test]
fn multi_page_sets_sequence_only() {
    let mut m = Metadata::new();
    apply_page_metadata(Some(&mut m), Some(&[3, 1, 7]));
    assert_eq!(vec![1, 3, 7], page_numbers(&m));
    assert_eq!(None, m.get(&tika_paged_text::PAGE_NUMBER));
}

// Java: TestPageAnchoring#duplicatePagesArePreservedSorted
#[test]
fn duplicate_pages_are_preserved_sorted() {
    let mut m = Metadata::new();
    apply_page_metadata(Some(&mut m), Some(&[2, 2, 1]));
    assert_eq!(vec![1, 2, 2], page_numbers(&m));
}

// Java: TestPageAnchoring#reapplicationClearsPriorValues
#[test]
fn reapplication_clears_prior_values() {
    let mut m = Metadata::new();
    apply_page_metadata(Some(&mut m), Some(&[1, 2, 3]));
    apply_page_metadata(Some(&mut m), Some(&[5]));
    assert_eq!(vec![5], page_numbers(&m));
    assert_eq!(Some("5"), m.get(&tika_paged_text::PAGE_NUMBER));
}

// Java: TestPageAnchoring#reapplicationFromSingleToMultiClearsPageNumber
#[test]
fn reapplication_from_single_to_multi_clears_page_number() {
    let mut m = Metadata::new();
    apply_page_metadata(Some(&mut m), Some(&[4]));
    assert_eq!(Some("4"), m.get(&tika_paged_text::PAGE_NUMBER));
    apply_page_metadata(Some(&mut m), Some(&[4, 5]));
    assert_eq!(vec![4, 5], page_numbers(&m));
    assert_eq!(None, m.get(&tika_paged_text::PAGE_NUMBER));
}

// Java: TestPageAnchoring#sheetMetadataMirrorsPageMetadata
#[test]
fn sheet_metadata_mirrors_page_metadata() {
    let sheets = |m: &Metadata| m.get_int_values(&office::SHEET_NUMBERS).unwrap();
    let mut m = Metadata::new();
    apply_sheet_metadata(Some(&mut m), Some(&[2, 4, 6]));
    assert_eq!(vec![2, 4, 6], sheets(&m));
    assert_eq!(
        None,
        m.get(&office::SHEET_NUMBER),
        "multi-sheet should leave SHEET_NUMBER unset"
    );
    let mut m2 = Metadata::new();
    apply_sheet_metadata(Some(&mut m2), Some(&[3]));
    assert_eq!(vec![3], sheets(&m2));
    assert_eq!(Some("3"), m2.get(&office::SHEET_NUMBER));
    let mut m3 = Metadata::new();
    apply_sheet_metadata(Some(&mut m3), Some(&[]));
    assert_eq!(vec![office::UNLINKED_SHEET], sheets(&m3));
    assert_eq!(None, m3.get(&office::SHEET_NUMBER));
}

// Not a Java test: `MachineMetadata.Endian`, the one hand-written type
// in the generated modules, and its closed choice.
#[test]
fn machine_endian() {
    use tika_core::metadata::machine_metadata::{ENDIAN, Endian};
    assert_eq!("Little", Endian::LITTLE.get_name());
    assert!(!Endian::LITTLE.is_msb());
    assert!(Endian::BIG.is_msb());
    let choices: Vec<&str> = ENDIAN
        .choices()
        .unwrap()
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(vec!["Big", "Little"], choices);
}
