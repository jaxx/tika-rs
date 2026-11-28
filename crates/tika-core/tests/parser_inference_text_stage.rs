// SPDX-License-Identifier: Apache-2.0

//! Port of `InferenceTextStageTest`. Java's `assertSame` on a unit's
//! target becomes: the unit's target holds that document, and a task's
//! write on it lands on that list entry.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use tika_core::error::TikaError;
use tika_core::metadata::{Metadata, http_headers, tika_core_properties};
use tika_core::mime::{MediaType, TEXT_PLAIN};
use tika_core::parser::ParseContext;
use tika_core::parser::inference::{
    Bound, Engine, InferenceBinding, InferenceDispatcher, InferenceSelection, InferenceTask,
    InferenceUnit, InputKind, lock,
};

struct NoEngine;

impl Engine for NoEngine {}

#[derive(Default)]
struct RecordingTask {
    runs: Mutex<Vec<Vec<InferenceUnit>>>,
}

impl RecordingTask {
    fn runs(&self) -> Vec<Vec<InferenceUnit>> {
        self.runs.lock().unwrap().clone()
    }
}

impl InferenceTask for RecordingTask {
    fn run(
        &self,
        _binding: &InferenceBinding,
        units: &[InferenceUnit],
        _engine: &dyn Engine,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        self.runs.lock().unwrap().push(units.to_vec());
        Ok(())
    }
}

fn text(id: &str, include: Option<BTreeSet<MediaType>>, max_bytes: i64) -> InferenceBinding {
    InferenceBinding::builder(id, "engine", InputKind::Text)
        .tasks(vec!["t".into()])
        .include(include)
        .max_bytes(max_bytes)
        .build()
}

fn doc(type_: &str, content: Option<&str>) -> Metadata {
    let mut m = Metadata::new();
    m.set(&http_headers::CONTENT_TYPE, type_);
    if let Some(c) = content {
        m.set(&tika_core_properties::TIKA_CONTENT, c);
    }
    m
}

fn bound(binding: InferenceBinding, task: Arc<dyn InferenceTask>) -> Bound {
    Bound::new(binding, Arc::new(NoEngine), vec![task])
}

fn content_type(unit: &InferenceUnit) -> String {
    lock(unit.get_target())
        .get(&http_headers::CONTENT_TYPE)
        .unwrap()
        .to_string()
}

fn warnings(m: &Metadata) -> String {
    m.get_values(&tika_core_properties::TIKA_META_EXCEPTION_WARNING)
        .join(" ")
}

// Java: InferenceTextStageTest#testEveryDocumentWithTextIsOneUnitOfOneRun
#[test]
fn test_every_document_with_text_is_one_unit_of_one_run() {
    let task = Arc::new(RecordingTask::default());
    let dispatcher = InferenceDispatcher::new(vec![bound(text("t", None, -1), task.clone())]);
    let root = doc("application/zip", Some("root text"));
    let child = doc("text/plain", Some("child text"));
    let blank = doc("image/png", Some("  "));
    let mut pages = doc("application/pdf", Some("pdf text"));
    pages.add(&tika_core_properties::INFERENCE_RELEASED, "PAGES");
    let mut list = vec![root, child, blank, pages];
    dispatcher
        .text(&mut list, &mut ParseContext::new())
        .unwrap();
    let runs = task.runs();
    assert_eq!(1, runs.len(), "the whole list in one run");
    let units = &runs[0];
    assert_eq!(
        2,
        units.len(),
        "blank content and a document released as pages are skipped"
    );
    assert_eq!("application/zip", content_type(&units[0]));
    assert_eq!(Some("root text"), units[0].get_text());
    assert_eq!(InputKind::Text, units[0].get_kind());
    assert_eq!("text/plain", content_type(&units[1]));
    assert_eq!(Some(&*TEXT_PLAIN), units[1].get_type());
    assert!(!units[0].is_lifted());
}

// Java: InferenceTextStageTest#testFiltersBudgetAndSelection
#[test]
fn test_filters_budget_and_selection() {
    let plain = Arc::new(RecordingTask::default());
    let small = Arc::new(RecordingTask::default());
    let dispatcher = InferenceDispatcher::new(vec![
        bound(
            text("plain", Some(BTreeSet::from([TEXT_PLAIN.clone()])), -1),
            plain.clone(),
        ),
        bound(text("small", None, 5), small.clone()),
    ]);
    let mut list = vec![
        doc("application/zip", Some("root text")),
        doc("text/plain", Some("abc")),
    ];
    dispatcher
        .text(&mut list, &mut ParseContext::new())
        .unwrap();
    assert_eq!(
        1,
        plain.runs()[0].len(),
        "_mime-include narrows by document type"
    );
    assert_eq!("text/plain", content_type(&plain.runs()[0][0]));
    assert_eq!(1, small.runs()[0].len(), "maxBytes drops the 9-byte root");
    assert!(warnings(&list[0]).contains("small over maxBytes: skipped 1 units"));

    let mut off = ParseContext::new();
    let mut selection = InferenceSelection::new();
    selection.set_enabled(false);
    off.set(Some(selection));
    dispatcher
        .text(&mut [doc("text/plain", Some("x"))], &mut off)
        .unwrap();
    assert_eq!(
        1,
        plain.runs().len(),
        "switched off for the request: no run"
    );
}

struct Broken;

impl InferenceTask for Broken {
    fn run(
        &self,
        _binding: &InferenceBinding,
        _units: &[InferenceUnit],
        _engine: &dyn Engine,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        panic!("boom");
    }
}

// Java: InferenceTextStageTest#testTaskFailureIsAWarningOnTheRoot
#[test]
fn test_task_failure_is_a_warning_on_the_root() {
    let dispatcher = InferenceDispatcher::new(vec![bound(text("t", None, -1), Arc::new(Broken))]);
    let mut list = vec![doc("text/plain", Some("hello"))];
    dispatcher
        .text(&mut list, &mut ParseContext::new())
        .unwrap();
    assert!(warnings(&list[0]).contains("inference binding t: boom"));
}

/// Writes a mark on each unit's destination.
struct Marking;

impl InferenceTask for Marking {
    fn run(
        &self,
        binding: &InferenceBinding,
        units: &[InferenceUnit],
        _engine: &dyn Engine,
        _context: &mut ParseContext,
    ) -> Result<(), TikaError> {
        for unit in units {
            lock(unit.get_destination()).add_str("mark", binding.get_id());
        }
        Ok(())
    }
}

#[test]
fn a_tasks_writes_land_on_the_list() {
    let dispatcher = InferenceDispatcher::new(vec![
        bound(text("one", None, -1), Arc::new(Marking)),
        bound(text("two", None, -1), Arc::new(Marking)),
    ]);
    let mut list = vec![
        doc("application/zip", Some("root text")),
        doc("text/plain", None),
        doc("text/plain", Some("child")),
    ];
    dispatcher
        .text(&mut list, &mut ParseContext::new())
        .unwrap();
    assert_eq!(&["one", "two"], list[0].get_values("mark"));
    assert!(list[1].get_values("mark").is_empty());
    assert_eq!(&["one", "two"], list[2].get_values("mark"));
    assert_eq!(
        Some("child"),
        list[2].get(&*tika_core_properties::TIKA_CONTENT)
    );
}
