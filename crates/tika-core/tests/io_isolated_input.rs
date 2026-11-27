// SPDX-License-Identifier: Apache-2.0

//! Port of `IsolatedInputTest`. JUnit's `assumeTrue(false)` (a placement or
//! symbolic links unavailable here) becomes an early return with a note.

mod common;

use std::path::Path;
use std::sync::Arc;

use common::{TempDir, is_temp_limit};
use tika_core::io::{IsolatedInput, Placement, TempBytesBudget};
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::parser::ParseContext;

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn file_name(input: &IsolatedInput) -> String {
    input
        .get_path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

// Java: IsolatedInputTest#testFixedNameInItsOwnDirectory
#[test]
fn test_fixed_name_in_its_own_directory() {
    let tmp = TempDir::new();
    let source = tmp.path().join("document.dat");
    std::fs::write(&source, b"content").unwrap();
    std::fs::write(tmp.path().join("other.dat"), b"other").unwrap();
    let dir;
    {
        let input = IsolatedInput::of(&source, &ParseContext::new()).unwrap();
        let path = input.get_path();
        dir = path.parent().unwrap().to_path_buf();
        assert!(path.is_absolute());
        assert_eq!("input", file_name(&input));
        assert_ne!(tmp.path(), dir);
        assert_eq!(vec!["input"], names(&dir));
        assert_eq!(b"content".to_vec(), std::fs::read(path).unwrap());
        // what a reader leaves behind goes with the directory
        std::fs::write(dir.join("input.idx"), [1]).unwrap();
    }
    assert!(!dir.exists());
    assert_eq!(b"content".to_vec(), std::fs::read(&source).unwrap());
    assert_eq!(vec!["document.dat", "other.dat"], names(tmp.path()));
}

// Java: IsolatedInputTest#testExtensionOfTheMediaType
#[test]
fn test_extension_of_the_media_type() {
    let tmp = TempDir::new();
    let source = tmp.path().join("document.dat");
    std::fs::write(&source, b"content").unwrap();
    let mut metadata = Metadata::new();
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, "document.dat");
    let name = |m: &Metadata| {
        file_name(&IsolatedInput::of_metadata(&source, m, &ParseContext::new()).unwrap())
    };
    assert_eq!("input", name(&metadata));
    metadata.set(&http_headers::CONTENT_TYPE, "application/pdf; charset=x");
    assert_eq!("input.pdf", name(&metadata));
    // the document's own spelling is kept when it is one of the type's extensions
    metadata.set(&http_headers::CONTENT_TYPE, "image/jpeg");
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, "photo.JPEG");
    assert_eq!("input.JPEG", name(&metadata));
    // otherwise the type's usual one
    metadata.set(&tika_core_properties::RESOURCE_NAME_KEY, "photo.txt");
    assert_eq!("input.jpg", name(&metadata));
    metadata.set(&http_headers::CONTENT_TYPE, "application/x-not-registered");
    assert_eq!("input", name(&metadata));
}

// Java: IsolatedInputTest#testEveryPlacementReadsTheSameAndLeavesTheSource
#[test]
fn test_every_placement_reads_the_same_and_leaves_the_source() {
    for placement in Placement::VALUES {
        let tmp = TempDir::new();
        let source = tmp.path().join("document.dat");
        std::fs::write(&source, b"content").unwrap();
        let input = match IsolatedInput::with_placements(
            &source,
            ".dat",
            &ParseContext::new(),
            &[placement],
        ) {
            Ok(input) => input,
            Err(e) => {
                eprintln!("skip: {placement:?} is not available here: {e}");
                continue;
            }
        };
        let dir = input.get_path().parent().unwrap().to_path_buf();
        assert_eq!(vec!["input.dat"], names(&dir), "{placement:?}");
        assert_eq!(
            b"content".to_vec(),
            std::fs::read(input.get_path()).unwrap()
        );
        assert_eq!(
            placement == Placement::SymbolicLink,
            input.get_path().is_symlink(),
            "{placement:?}"
        );
        drop(input);
        assert!(!dir.exists(), "{placement:?}");
        assert_eq!(b"content".to_vec(), std::fs::read(&source).unwrap());
    }
}

// Java: IsolatedInputTest#testSourceThatIsARelativeLink
#[test]
fn test_source_that_is_a_relative_link() {
    let tmp = TempDir::new();
    std::fs::write(tmp.path().join("document.dat"), b"content").unwrap();
    let link = tmp.path().join("link.dat");
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink("document.dat", &link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file("document.dat", &link);
    if let Err(e) = made {
        eprintln!("skip: no symbolic links here: {e}");
        return;
    }
    let input = IsolatedInput::of(&link, &ParseContext::new()).unwrap();
    assert_eq!(
        b"content".to_vec(),
        std::fs::read(input.get_path()).unwrap()
    );
}

// Java: IsolatedInputTest#testCopyIsChargedToTheTempBudget (TIKA-5075)
#[test]
fn test_copy_is_charged_to_the_temp_budget() {
    for placement in [Placement::SmallCopy, Placement::Copy] {
        let tmp = TempDir::new();
        let source = tmp.path().join("document.dat");
        std::fs::write(&source, [0u8; 1000]).unwrap();
        let budget = Arc::new(TempBytesBudget::new(1500));
        let mut context = ParseContext::new();
        context.set_arc(Some(budget.clone()));
        {
            let _input =
                IsolatedInput::with_placements(&source, "", &context, &[placement]).unwrap();
            assert_eq!(1000, budget.reserved_bytes(), "{placement:?}");
            // a second copy does not fit
            let e =
                IsolatedInput::with_placements(&source, "", &context, &[placement]).unwrap_err();
            assert!(is_temp_limit(&e), "{placement:?}: {e}");
        }
        assert_eq!(0, budget.reserved_bytes(), "{placement:?}");
    }
}

#[test]
#[should_panic(expected = "not a file extension: .tar.gz")]
fn rejects_a_bad_extension() {
    let tmp = TempDir::new();
    let _ = IsolatedInput::with_extension(tmp.path(), ".tar.gz", &ParseContext::new());
}

#[test]
fn close_is_idempotent_and_a_missing_source_leaves_nothing() {
    let tmp = TempDir::new();
    let source = tmp.path().join("document.dat");
    std::fs::write(&source, b"content").unwrap();
    let mut input = IsolatedInput::of(&source, &ParseContext::new()).unwrap();
    input.close();
    input.close();
    assert!(!input.get_path().exists());
    assert!(IsolatedInput::of(&tmp.path().join("missing"), &ParseContext::new()).is_err());
}
