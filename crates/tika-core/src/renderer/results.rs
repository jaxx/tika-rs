// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.renderer.RenderResult`, `RenderResults` and
//! `PageBasedRenderResults`.

use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use crate::io::{TemporaryResources, TikaInputStream};
use crate::metadata::{Metadata, tika_paged_text};

/// `RenderResult.STATUS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RenderStatus {
    Success,
    Exception,
    Timeout,
}

/// What a render produced (Java's `Object result`).
#[derive(Clone)]
pub enum Rendering {
    /// An image file, deleted when the result closes.
    Path(PathBuf),
    /// An in-memory rendering, handed on as a stream's open container;
    /// released when the last handle drops (Java closes a `Closeable`
    /// result with the result).
    Container(Arc<dyn Any + Send + Sync>),
}

impl fmt::Debug for Rendering {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Rendering::Path(p) => f.debug_tuple("Path").field(p).finish(),
            Rendering::Container(_) => f.write_str("Container(..)"),
        }
    }
}

/// `RenderResult`: one rendering, its id and metadata (page number,
/// embedded path, ...). Closing it deletes a rendered file; so does
/// dropping it unclosed.
#[derive(Debug)]
pub struct RenderResult {
    status: RenderStatus,
    id: i32,
    result: Option<Rendering>,
    metadata: Metadata,
}

impl RenderResult {
    pub fn new(
        status: RenderStatus,
        id: i32,
        result: Option<Rendering>,
        metadata: Metadata,
    ) -> Self {
        RenderResult {
            status,
            id,
            result,
            metadata,
        }
    }

    /// `getInputStream()`: the rendered file, or a placeholder stream whose
    /// open container is the rendering (an `Arc<dyn Any + Send + Sync>`).
    pub fn get_input_stream(&mut self) -> io::Result<TikaInputStream> {
        match &self.result {
            Some(Rendering::Path(path)) => {
                TikaInputStream::from_path_with(path, &mut self.metadata)
            }
            Some(Rendering::Container(c)) => {
                // the rendering rides in the open container, not the stream
                let mut tis = TikaInputStream::placeholder();
                tis.set_open_container(Arc::clone(c));
                Ok(tis)
            }
            None => {
                // Java sets a null open container: none
                Ok(TikaInputStream::placeholder())
            }
        }
    }

    pub fn get_metadata(&self) -> &Metadata {
        &self.metadata
    }

    pub fn get_status(&self) -> RenderStatus {
        self.status
    }

    pub fn get_id(&self) -> i32 {
        self.id
    }

    /// `close()`: deletes a rendered file and releases a rendering. Later
    /// calls do nothing.
    pub fn close(&mut self) -> io::Result<()> {
        match self.result.take() {
            Some(Rendering::Path(path)) => std::fs::remove_file(path),
            _ => Ok(()),
        }
    }
}

impl Drop for RenderResult {
    fn drop(&mut self) {
        if let Err(e) = self.close() {
            log::warn!("could not delete a rendering: {e}");
        }
    }
}

/// `RenderResults` (and `PageBasedRenderResults`, made with
/// [`page_based`](Self::page_based)): the results of one render call.
/// Closing it closes every result, last added first, then the temporary
/// resources it was given.
#[derive(Debug)]
pub struct RenderResults {
    tmp: TemporaryResources,
    results: Vec<RenderResult>,
    /// `PageBasedRenderResults`: indices into `results` by page number.
    pages: Option<HashMap<i32, Vec<usize>>>,
}

impl RenderResults {
    /// `new RenderResults(tmp)`.
    pub fn new(tmp: TemporaryResources) -> Self {
        RenderResults {
            tmp,
            results: Vec::new(),
            pages: None,
        }
    }

    /// `new PageBasedRenderResults(tmp)`: results also found by their
    /// `tk:page:number`.
    pub fn page_based(tmp: TemporaryResources) -> Self {
        RenderResults {
            pages: Some(HashMap::new()),
            ..Self::new(tmp)
        }
    }

    pub fn is_page_based(&self) -> bool {
        self.pages.is_some()
    }

    /// `add(result)`.
    pub fn add(&mut self, result: RenderResult) {
        if let Some(pages) = &mut self.pages {
            if let Some(page) = result.get_metadata().get_int(&tika_paged_text::PAGE_NUMBER) {
                pages.entry(page).or_default().push(self.results.len());
            }
        }
        self.results.push(result);
    }

    /// `getResults()`.
    pub fn get_results(&self) -> &[RenderResult] {
        &self.results
    }

    pub fn get_results_mut(&mut self) -> &mut [RenderResult] {
        &mut self.results
    }

    /// `PageBasedRenderResults.getPage(pageNumber)`: `None` for a page with
    /// no results, and always for plain results (which have no such
    /// method in Java).
    pub fn get_page(&self, page_number: i32) -> Option<Vec<&RenderResult>> {
        let indices = self.pages.as_ref()?.get(&page_number)?;
        Some(indices.iter().map(|&i| &self.results[i]).collect())
    }

    /// `close()`: every result (last first), then the temporary resources;
    /// all are closed, the first failure returned.
    pub fn close(&mut self) -> io::Result<()> {
        let mut first = None;
        for result in self.results.iter_mut().rev() {
            if let Err(e) = result.close() {
                first.get_or_insert(e);
            }
        }
        if let Err(e) = self.tmp.close() {
            first.get_or_insert(e);
        }
        first.map_or(Ok(()), Err)
    }
}
