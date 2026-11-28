// SPDX-License-Identifier: Apache-2.0

//! What `ToMarkdownContentHandler` builds on: the commonmark-java node
//! tree and Markdown renderer (with the GFM table and strikethrough
//! extensions and Tika's `FastMarkdownTextRenderer`), and Tika's
//! `HtmlTableRecorder`.

pub(crate) mod html_table_recorder;
pub(crate) mod node;
pub(crate) mod render;

#[cfg(test)]
mod fast_text_renderer_tests;
