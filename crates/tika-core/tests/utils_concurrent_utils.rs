// SPDX-License-Identifier: Apache-2.0

//! `ConcurrentUtilsTest`, plus a context executor and a panicking task.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tika_core::parser::ParseContext;
use tika_core::utils::concurrent_utils::{self, ExecutorService, Future, Task};

// Java: ConcurrentUtilsTest#testExecuteThread
#[test]
fn test_execute_thread() {
    let context = ParseContext::new();
    let name = Arc::new(Mutex::new(None));
    let seen = Arc::clone(&name);
    let result = concurrent_utils::execute(
        &context,
        Box::new(move || {
            *seen.lock().unwrap() = std::thread::current().name().map(str::to_string);
        }),
    );
    assert!(result.get().is_ok());
    assert_eq!(Some("Tika Thread".to_string()), *name.lock().unwrap());
}

/// An executor that runs each task at once, on the caller's thread.
struct Inline(AtomicUsize);

impl ExecutorService for Inline {
    fn submit(&self, task: Task) -> Future {
        self.0.fetch_add(1, Ordering::SeqCst);
        let (task, future) = Future::task(task);
        task();
        future
    }
}

// Java: ConcurrentUtilsTest#testExecuteExecutor
// Java stores the executor under `SimpleThreadPoolExecutor.class`, which
// `execute`'s `context.get(ExecutorService.class)` does not see, so its
// task runs on a thread too; this one is stored under the interface key.
#[test]
fn test_execute_executor() {
    let mut context = ParseContext::new();
    let executor = Arc::new(Inline(AtomicUsize::new(0)));
    context.set(Some(Arc::clone(&executor) as Arc<dyn ExecutorService>));
    let result = concurrent_utils::execute(&context, Box::new(|| {}));
    assert!(result.get().is_ok());
    assert_eq!(1, executor.0.load(Ordering::SeqCst));
}

#[test]
fn a_failing_task_fails_get() {
    let result = concurrent_utils::execute(&ParseContext::new(), Box::new(|| panic!("boom")));
    let payload = result.get().unwrap_err();
    assert_eq!(Some(&"boom"), payload.downcast_ref::<&str>());
    let (task, future) = Future::task(Box::new(|| {}));
    drop(task);
    assert!(future.get().is_err(), "never run");
}
