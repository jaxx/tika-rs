// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.EngineRegistry`.

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use super::Engine;
use crate::error::TikaError;

/// `EngineRegistry`: the `"engines"` map, user-chosen name to engine,
/// built once at config load and closed once with it. Keeps the order the
/// engines were given (Java: a `LinkedHashMap`).
#[derive(Clone, Default)]
pub struct EngineRegistry {
    engines: Vec<(String, Arc<dyn Engine>)>,
}

impl EngineRegistry {
    /// `new EngineRegistry(engines)`: a repeated name keeps its first
    /// place and its last engine, as a `LinkedHashMap` does.
    pub fn new(engines: impl IntoIterator<Item = (String, Arc<dyn Engine>)>) -> Self {
        let mut list: Vec<(String, Arc<dyn Engine>)> = Vec::new();
        for (name, engine) in engines {
            match list.iter_mut().find(|(n, _)| *n == name) {
                Some(slot) => slot.1 = engine,
                None => list.push((name, engine)),
            }
        }
        EngineRegistry { engines: list }
    }

    /// `get(name)`.
    pub fn get(&self, name: &str) -> Option<&Arc<dyn Engine>> {
        self.engines.iter().find(|(n, _)| n == name).map(|(_, e)| e)
    }

    /// `getEngines()`, in order.
    pub fn get_engines(&self) -> &[(String, Arc<dyn Engine>)] {
        &self.engines
    }

    /// `close()`: closes every engine; one failure does not skip the
    /// rest, and the first is returned. A panicking engine counts as a
    /// failure (Java catches `RuntimeException` and wraps it in an
    /// `IOException`).
    pub fn close(&self) -> io::Result<()> {
        let mut first = None;
        for (name, engine) in &self.engines {
            let result = catch_unwind(AssertUnwindSafe(|| engine.close()))
                .unwrap_or_else(|p| Err(io::Error::other(TikaError::from_panic(&*p).to_string())));
            if let Err(e) = result {
                log::warn!("engine {name} failed to close: {e}");
                first.get_or_insert(e);
            }
        }
        first.map_or(Ok(()), Err)
    }
}
