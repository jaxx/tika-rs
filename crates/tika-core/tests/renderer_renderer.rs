// SPDX-License-Identifier: Apache-2.0

//! The `renderer` package beyond `RenderSettings` (no Java tests):
//! `CompositeRenderer` dispatch, render results and their cleanup, page
//! lookup, requests, and the id tracker.

use std::any::Any;
use std::collections::BTreeSet;
use std::io::Read;
use std::sync::Arc;

use tika_core::error::TikaError;
use tika_core::io::{TemporaryResources, TikaInputStream};
use tika_core::metadata::{Metadata, Property, dublin_core, tika_paged_text};
use tika_core::mime::MediaType;
use tika_core::parser::ParseContext;
use tika_core::renderer::{
    CompositeRenderer, PageRangeRequest, RenderRequest, RenderResult, RenderResults, RenderStatus,
    Renderer, Rendering, RenderingTracker,
};

/// Renders one in-memory result per page of the first page range, naming
/// itself in the rendering.
#[derive(Debug)]
struct NamedRenderer {
    name: &'static str,
    types: &'static [&'static str],
}

impl Renderer for NamedRenderer {
    fn get_supported_types(&self, _context: &ParseContext) -> BTreeSet<MediaType> {
        self.types
            .iter()
            .map(|t| MediaType::parse(t).unwrap())
            .collect()
    }

    fn render(
        &self,
        _tis: &mut TikaInputStream,
        _metadata: &mut Metadata,
        _context: &mut ParseContext,
        requests: &[&dyn RenderRequest],
    ) -> Result<RenderResults, TikaError> {
        let range = requests
            .iter()
            .find_map(|r| r.as_any().downcast_ref::<PageRangeRequest>())
            .copied()
            .unwrap_or(PageRangeRequest::RENDER_ALL);
        let mut results = RenderResults::page_based(TemporaryResources::new());
        let to = if range.get_to() < 0 {
            2
        } else {
            range.get_to()
        };
        for page in range.get_from()..=to {
            let mut m = Metadata::new();
            m.set_int(&tika_paged_text::PAGE_NUMBER, page);
            let rendering: Arc<dyn Any + Send + Sync> = Arc::new(format!("{} p{page}", self.name));
            results.add(RenderResult::new(
                RenderStatus::Success,
                page,
                Some(Rendering::Container(rendering)),
                m,
            ));
        }
        Ok(results)
    }
}

fn composite() -> CompositeRenderer {
    CompositeRenderer::new(vec![
        Arc::new(NamedRenderer {
            name: "pdf",
            types: &["application/pdf", "image/emf"],
        }),
        // a later renderer wins a shared type
        Arc::new(NamedRenderer {
            name: "emf",
            types: &["image/emf"],
        }),
    ])
}

fn render(r: &CompositeRenderer, dc_type: Option<&str>) -> Result<RenderResults, TikaError> {
    let mut metadata = Metadata::new();
    if let Some(t) = dc_type {
        metadata.set(&dublin_core::TYPE, t);
    }
    let request = PageRangeRequest::new(2, 3);
    r.render(
        &mut TikaInputStream::from_bytes(Vec::new()),
        &mut metadata,
        &mut ParseContext::new(),
        &[&request],
    )
}

fn rendering_text(result: &mut RenderResult) -> String {
    let tis = result.get_input_stream().unwrap();
    let container = tis.open_container::<Arc<dyn Any + Send + Sync>>().unwrap();
    container.downcast_ref::<String>().unwrap().clone()
}

#[test]
fn composite_dispatches_on_dc_type() {
    let r = composite();
    let types: Vec<String> = r
        .get_supported_types(&ParseContext::new())
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(vec!["application/pdf", "image/emf"], types);

    let mut results = render(&r, Some("application/pdf")).unwrap();
    assert_eq!(2, results.get_results().len());
    assert_eq!("pdf p2", rendering_text(&mut results.get_results_mut()[0]));
    let mut results = render(&r, Some("image/emf")).unwrap();
    assert_eq!("emf p2", rendering_text(&mut results.get_results_mut()[0]));
    assert!(
        r.get_leaf_renderer(&MediaType::parse("image/emf").unwrap())
            .is_some()
    );
    assert!(
        r.get_leaf_renderer(&MediaType::parse("text/plain").unwrap())
            .is_none()
    );
}

#[test]
fn composite_errors() {
    let r = composite();
    let message = |t: Option<&str>| render(&r, t).unwrap_err().to_string();
    assert_eq!("need to specify file type in metadata", message(None));
    assert_eq!(
        "can't parse mediaType: not a type",
        message(Some("not a type"))
    );
    assert_eq!(
        "I regret I can't find a renderer for text/plain",
        message(Some("text/plain"))
    );
}

#[test]
fn page_based_results_by_page() {
    let mut results = render(&composite(), Some("application/pdf")).unwrap();
    assert!(results.is_page_based());
    let page3 = results.get_page(3).unwrap();
    assert_eq!(1, page3.len());
    assert_eq!(3, page3[0].get_id());
    assert_eq!(RenderStatus::Success, page3[0].get_status());
    assert!(results.get_page(1).is_none());
    // plain results have no page index
    let mut plain = RenderResults::new(TemporaryResources::new());
    let mut m = Metadata::new();
    m.set_int(&tika_paged_text::PAGE_NUMBER, 1);
    plain.add(RenderResult::new(RenderStatus::Success, 1, None, m));
    assert!(plain.get_page(1).is_none());
    results.close().unwrap();
    plain.close().unwrap();
}

#[test]
fn file_results_are_read_and_deleted_on_close() {
    let path = temp_path("page1.png");
    std::fs::write(&path, b"png bytes").unwrap();
    let tmp = TemporaryResources::new();
    let closed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = closed.clone();
    tmp.add_resource(move || {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    });
    let mut results = RenderResults::new(tmp);
    results.add(RenderResult::new(
        RenderStatus::Success,
        1,
        Some(Rendering::Path(path.clone())),
        Metadata::new(),
    ));
    let mut bytes = Vec::new();
    results.get_results_mut()[0]
        .get_input_stream()
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(b"png bytes".to_vec(), bytes);
    results.close().unwrap();
    assert!(!path.exists());
    assert!(closed.load(std::sync::atomic::Ordering::SeqCst));
    // closing again does nothing
    results.close().unwrap();
}

#[test]
fn a_dropped_result_deletes_its_file() {
    let path = temp_path("page.png");
    std::fs::write(&path, b"x").unwrap();
    drop(RenderResult::new(
        RenderStatus::Exception,
        7,
        Some(Rendering::Path(path.clone())),
        Metadata::new(),
    ));
    assert!(!path.exists());
}

#[test]
fn page_range_request() {
    assert_eq!(PageRangeRequest::new(1, -1), PageRangeRequest::RENDER_ALL);
    let r = PageRangeRequest::new(2, 5);
    assert_eq!((2, 5), (r.get_from(), r.get_to()));
    let request: &dyn RenderRequest = &r;
    assert_eq!(
        Some(&r),
        request.as_any().downcast_ref::<PageRangeRequest>()
    );
}

#[test]
fn tracker_ids_start_at_one() {
    let mut context = ParseContext::new();
    context.set(Some(RenderingTracker::new()));
    let tracker = context.get::<RenderingTracker>().unwrap();
    assert_eq!(1, tracker.get_next_id());
    assert_eq!(2, tracker.get_next_id());
}

#[test]
fn paged_text_keys() {
    assert_eq!("tk:page:number", tika_paged_text::PAGE_NUMBER.name());
    assert_eq!("tk:page:numbers", tika_paged_text::PAGE_NUMBERS.name());
    assert_eq!("tk:page:rotation", tika_paged_text::PAGE_ROTATION.name());
    assert!(Property::get("tk:page:numbers").is_some());
    assert_eq!(-1, tika_paged_text::UNLINKED_PAGE);
}

/// A file path unique to this test run.
fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("tika-rs-render-{}-{name}", std::process::id()))
}
