// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference`: inference bindings, what
//! is offered to which engine, buffered per document tree and run at its
//! end. Experimental in Tika 4.1 and 4.2.

mod engine;
mod engine_registry;
mod inference_binding;
mod inference_dispatcher;
mod inference_selection;
mod inference_task;
mod inference_unit;
mod input_kind;
mod media_config;
mod media_formats;
mod modality;
mod text_chunker;

pub use engine::Engine;
pub use engine_registry::EngineRegistry;
pub use inference_binding::{
    Builder as InferenceBindingBuilder, DEFAULT_MIN_PIXELS, InferenceBinding,
};
pub use inference_dispatcher::{Bound, InferenceDispatcher, MAX_MEDIA_UNITS};
pub use inference_selection::InferenceSelection;
pub use inference_task::InferenceTask;
pub use inference_unit::{InferenceUnit, SharedMetadata, lock, shared};
pub use input_kind::InputKind;
pub use media_config::{MediaConfig, Segment};
pub use media_formats::{DEFAULT_ALLOWED_FORMATS, MediaFormats};
pub use modality::Modality;
pub use text_chunker::TextChunker;
