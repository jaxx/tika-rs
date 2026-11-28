// SPDX-License-Identifier: Apache-2.0

//! Port of `EngineRegistryTest`.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tika_core::parser::inference::{Engine, EngineRegistry};

struct Recording {
    failure: Option<&'static str>,
    closed: AtomicBool,
}

impl Recording {
    fn new(failure: Option<&'static str>) -> Arc<Self> {
        Arc::new(Recording {
            failure,
            closed: AtomicBool::new(false),
        })
    }

    fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

impl Engine for Recording {
    fn close(&self) -> io::Result<()> {
        self.closed.store(true, Ordering::SeqCst);
        match self.failure {
            Some(m) => Err(io::Error::other(m)),
            None => Ok(()),
        }
    }
}

struct Plain;

impl Engine for Plain {}

// Java: EngineRegistryTest#testCloseReachesEveryEngineAndRethrowsTheFirstFailure
#[test]
fn test_close_reaches_every_engine_and_rethrows_the_first_failure() {
    let a = Recording::new(None);
    let b = Recording::new(Some("b down"));
    let c = Recording::new(Some("c down"));
    let engines: Vec<(String, Arc<dyn Engine>)> = vec![
        ("a".into(), a.clone()),
        ("b".into(), b.clone()),
        ("c".into(), c.clone()),
        ("d".into(), Arc::new(Plain)),
    ];
    let thrown = EngineRegistry::new(engines).close().unwrap_err();
    assert_eq!("b down", thrown.to_string());
    assert!(
        a.closed() && b.closed() && c.closed(),
        "a failure does not skip the rest"
    );
}

struct Panicking;

impl Engine for Panicking {
    fn close(&self) -> io::Result<()> {
        panic!("closing went wrong");
    }
}

#[test]
fn lookup_order_and_a_panicking_engine() {
    let a = Recording::new(None);
    let engines: Vec<(String, Arc<dyn Engine>)> = vec![
        ("x".into(), Arc::new(Panicking)),
        ("a".into(), Arc::new(Plain)),
        // a repeated name keeps its place and takes the later engine
        ("x".into(), a.clone()),
    ];
    let registry = EngineRegistry::new(engines);
    let names: Vec<&str> = registry
        .get_engines()
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    assert_eq!(vec!["x", "a"], names);
    assert!(registry.get("a").is_some() && registry.get("nope").is_none());
    registry.close().unwrap();
    assert!(a.closed());

    let engines: Vec<(String, Arc<dyn Engine>)> =
        vec![("p".into(), Arc::new(Panicking)), ("a".into(), a.clone())];
    let e = EngineRegistry::new(engines).close().unwrap_err();
    assert!(e.to_string().contains("closing went wrong"), "{e}");
}
