// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.utils.ConcurrentUtils`, with the slice of
//! `java.util.concurrent` it uses: an [`ExecutorService`] a caller may put
//! in the [`ParseContext`] and the [`Future`] of a task.

use std::any::Any;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use crate::parser::ParseContext;

/// A task: Java's `Runnable`.
pub type Task = Box<dyn FnOnce() + Send + 'static>;

/// `java.util.concurrent.ExecutorService`, as far as Tika uses it: run a
/// task, eventually. Stored in the context as `Arc<dyn ExecutorService>`.
pub trait ExecutorService: Send + Sync {
    /// `submit(runnable)`.
    fn submit(&self, task: Task) -> Future;
}

/// `Future<?>` of a `Runnable`: [`get`](Future::get) waits for it.
#[derive(Debug)]
pub struct Future {
    done: Receiver<Result<(), Box<dyn Any + Send>>>,
}

impl Future {
    /// Wraps `task` so that the returned future completes when it has
    /// run (Java `new FutureTask<>(runnable, null)`); the executor runs
    /// the wrapped task.
    pub fn task(task: Task) -> (Task, Future) {
        let (tx, rx) = mpsc::channel();
        let run: Task = Box::new(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task));
            // the future may have been dropped
            let _ = tx.send(result);
        });
        (run, Future { done: rx })
    }

    /// `get()`: waits for the task. Java returns `null`, or throws an
    /// `ExecutionException` with what the task threw; here `Err` holds the
    /// task's panic payload. A task that was dropped without running (its
    /// executor shut down) is an `Err` too (Java's `CancellationException`).
    pub fn get(self) -> Result<(), Box<dyn Any + Send>> {
        self.done
            .recv()
            .unwrap_or_else(|_| Err(Box::new("the task was dropped without running")))
    }
}

/// `execute(context, runnable)`: on the context's [`ExecutorService`] if
/// it has one, else on a new thread named `Tika Thread`.
pub fn execute(context: &ParseContext, runnable: Task) -> Future {
    if let Some(executor) = context.get::<Arc<dyn ExecutorService>>() {
        return executor.submit(runnable);
    }
    let (task, future) = Future::task(runnable);
    std::thread::Builder::new()
        .name("Tika Thread".to_string())
        .spawn(task)
        // Java's Thread.start throws OutOfMemoryError when it cannot
        .expect("could not start a Tika Thread");
    future
}
