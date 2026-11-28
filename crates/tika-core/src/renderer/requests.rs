// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.renderer.RenderRequest` and `PageRangeRequest`.

use std::any::Any;
use std::fmt::Debug;

/// `RenderRequest`: what to render; each format and use case has its own
/// kind (a page range, a box on a page, a time offset). A renderer finds
/// the kinds it knows with [`as_any`](Self::as_any) (Java `instanceof`).
pub trait RenderRequest: Debug + Send + Sync {
    fn as_any(&self) -> &dyn Any;
}

/// `PageRangeRequest`: the pages to render, 1-based, `to` inclusive (`-1`
/// for the last page).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageRangeRequest {
    from: i32,
    to: i32,
}

impl PageRangeRequest {
    /// `RENDER_ALL`: every page.
    pub const RENDER_ALL: PageRangeRequest = PageRangeRequest { from: 1, to: -1 };

    pub fn new(from: i32, to: i32) -> Self {
        PageRangeRequest { from, to }
    }

    pub fn get_from(&self) -> i32 {
        self.from
    }

    pub fn get_to(&self) -> i32 {
        self.to
    }
}

impl RenderRequest for PageRangeRequest {
    fn as_any(&self) -> &dyn Any {
        self
    }
}
