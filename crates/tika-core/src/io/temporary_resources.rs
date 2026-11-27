// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.TemporaryResources`.

use std::any::Any;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use crate::error::TikaError;
use crate::io::TempBytesBudget;
use crate::io::filename_utils::get_suffix_from_path;
use crate::java::io::{create_temp_file, lock};
use crate::java::java_is_blank;
use crate::metadata::{Metadata, tika_core_properties};

/// A registered resource: Java's `Closeable` as a one-shot close action.
pub type Resource = Box<dyn FnOnce() -> io::Result<()> + Send>;

/// Bytes written to one temp file under the current [`TempBytesBudget`].
type Charge = Arc<AtomicI64>;

#[derive(Default)]
struct Inner {
    /// Closed last-added first (Java `addFirst`).
    resources: Vec<Resource>,
    temp_file_dir: Option<PathBuf>,
    temp_budget: Option<Arc<TempBytesBudget>>,
    charged: HashMap<PathBuf, Charge>,
}

impl Inner {
    fn release_all_charges(&mut self) {
        if let Some(b) = &self.temp_budget {
            for c in self.charged.values() {
                b.release(c.load(Ordering::SeqCst));
            }
        }
        self.charged.clear();
    }
}

impl Drop for Inner {
    /// Not in Java (which leaks an unclosed instance's files): the last
    /// handle going away closes what is left.
    fn drop(&mut self) {
        let resources = std::mem::take(&mut self.resources);
        if let Err(e) = close_all(resources.into_iter().rev()) {
            log::warn!("TemporaryResources dropped unclosed; close failed: {e}");
        }
        self.release_all_charges();
    }
}

/// Temp files and other resources that live until [`close`](Self::close).
/// A cheap handle: clones share one set of resources, as Java callers share
/// one instance.
#[derive(Clone, Default)]
pub struct TemporaryResources {
    inner: Arc<Mutex<Inner>>,
}

impl std::fmt::Debug for TemporaryResources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TemporaryResources")
    }
}

impl TemporaryResources {
    pub fn new() -> Self {
        Self::default()
    }

    /// `true` when both handles share one set of resources.
    pub fn same(&self, other: &TemporaryResources) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// Where temp files go (`None`: the system temp directory).
    pub fn set_temporary_file_directory(&self, dir: Option<PathBuf>) {
        lock(&self.inner).temp_file_dir = dir;
    }

    /// A new temp file `apache-tika-<random><suffix>`, deleted on close; a
    /// blank suffix becomes `.tmp`.
    pub fn create_temp_file(&self, suffix: &str) -> io::Result<PathBuf> {
        let actual_suffix = if java_is_blank(suffix) {
            ".tmp"
        } else {
            suffix
        };
        let dir = lock(&self.inner).temp_file_dir.clone();
        let path = create_temp_file(dir.as_deref(), "apache-tika-", actual_suffix)?;
        let p = path.clone();
        self.add_resource(move || {
            if let Err(e) = std::fs::remove_file(&p) {
                // Java falls back to deleteOnExit, which Rust has no equivalent of
                log::warn!("delete tmp file fail ({}): {e}", p.display());
            }
            Ok(())
        });
        Ok(path)
    }

    /// Java `createTempFile(Metadata)`: suffix from the resource name.
    pub fn create_temp_file_for(&self, metadata: &Metadata) -> io::Result<PathBuf> {
        match metadata.get(&tika_core_properties::RESOURCE_NAME_KEY) {
            Some(name) if !java_is_blank(name) => self.create_temp_file(get_suffix_from_path(name)),
            _ => self.create_temp_file(""),
        }
    }

    /// Charge temp-file writes to `budget`. The first budget wins; bytes
    /// already written are charged now, and if they do not fit they are
    /// forgotten (the budget is then marked reached).
    pub fn set_temp_budget(&self, budget: Option<Arc<TempBytesBudget>>) {
        let mut g = lock(&self.inner);
        let Some(budget) = budget else { return };
        if g.temp_budget.is_some() {
            return;
        }
        let written: i64 = g.charged.values().map(|c| c.load(Ordering::SeqCst)).sum();
        let fits = budget.try_reserve(written);
        g.temp_budget = Some(budget);
        if !fits {
            g.charged.clear();
        }
    }

    /// Open (create or truncate) `temp_file` for writing; every byte written
    /// is charged to the temp budget. Re-opening a file replaces its charge.
    pub fn new_output_stream(&self, temp_file: &Path) -> io::Result<ChargingOutputStream> {
        let out = File::create(temp_file)?;
        self.release(temp_file);
        let charge: Charge = Arc::new(AtomicI64::new(0));
        lock(&self.inner)
            .charged
            .insert(temp_file.to_path_buf(), charge.clone());
        Ok(ChargingOutputStream {
            out: Some(out),
            charge,
            tmp: self.clone(),
        })
    }

    /// Delete `temp_file` (if present) and return its charge.
    pub fn delete_temp_file(&self, temp_file: &Path) -> io::Result<()> {
        let r = match std::fs::remove_file(temp_file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        };
        self.release(temp_file);
        r
    }

    fn charge(&self, charge: &Charge, n: i64) -> io::Result<()> {
        let budget = lock(&self.inner).temp_budget.clone();
        if let Some(b) = budget {
            if !b.try_reserve(n) {
                return Err(TikaError::temp_limit_reached(b.max_bytes()).into_io_error());
            }
        }
        charge.fetch_add(n, Ordering::SeqCst);
        Ok(())
    }

    fn release(&self, path: &Path) {
        let mut g = lock(&self.inner);
        if let Some(c) = g.charged.remove(path) {
            if let Some(b) = &g.temp_budget {
                b.release(c.load(Ordering::SeqCst));
            }
        }
    }

    /// Register `resource` to be closed (before anything registered earlier).
    pub fn add_resource(&self, resource: impl FnOnce() -> io::Result<()> + Send + 'static) {
        lock(&self.inner).resources.push(Box::new(resource));
    }

    /// Close every resource, last-added first. All are closed even when some
    /// fail; the first failure is returned (a panic is resumed after all
    /// have run). Then every temp-file charge is returned to the budget.
    pub fn close(&self) -> io::Result<()> {
        struct ReleaseCharges<'a>(&'a TemporaryResources);
        impl Drop for ReleaseCharges<'_> {
            fn drop(&mut self) {
                lock(&self.0.inner).release_all_charges();
            }
        }
        let _finally = ReleaseCharges(self);
        let resources = std::mem::take(&mut lock(&self.inner).resources);
        close_all(resources.into_iter().rev())
    }

    /// Java `dispose()`: close, as a `TikaException`.
    pub fn dispose(&self) -> crate::error::Result<()> {
        self.close()
            .map_err(|e| TikaError::tika("Failed to close temporary resources").with_source(e))
    }
}

/// Java `TemporaryResources.ChargingOutputStream`: charges the temp budget
/// before each write; over budget the write fails with a carried
/// `TempLimitReached` ([`TikaError::into_io_error`]).
pub struct ChargingOutputStream {
    out: Option<File>,
    charge: Charge,
    tmp: TemporaryResources,
}

impl ChargingOutputStream {
    /// Java `close()`; further writes fail.
    pub fn close(&mut self) -> io::Result<()> {
        if let Some(mut f) = self.out.take() {
            f.flush()?;
        }
        Ok(())
    }
}

impl Write for ChargingOutputStream {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.write_all(b)?;
        Ok(b.len())
    }

    fn write_all(&mut self, b: &[u8]) -> io::Result<()> {
        self.tmp.charge(&self.charge, b.len() as i64)?;
        self.out
            .as_mut()
            .ok_or_else(|| io::Error::other("Stream Closed"))?
            .write_all(b)
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.out.as_mut() {
            Some(f) => f.flush(),
            None => Ok(()),
        }
    }
}

/// Java `TemporaryResources.closeAll` as a builder: run every close, keep
/// the first failure, resume the first panic after all have run. Later
/// failures are logged (Java attaches them as suppressed).
#[derive(Default)]
pub struct Closer {
    first: Option<io::Error>,
    panic: Option<Box<dyn Any + Send>>,
}

impl Closer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn close(&mut self, f: impl FnOnce() -> io::Result<()>) {
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if self.first.is_none() {
                    self.first = Some(e);
                } else {
                    log::debug!("suppressed close failure: {e}");
                }
            }
            Err(p) => {
                if self.panic.is_none() {
                    self.panic = Some(p);
                } else {
                    log::debug!("suppressed close panic");
                }
            }
        }
    }

    pub fn finish(self) -> io::Result<()> {
        if let Some(p) = self.panic {
            resume_unwind(p);
        }
        match self.first {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

/// Java `TemporaryResources.closeAll(Closeable...)`.
pub fn close_all<F: FnOnce() -> io::Result<()>>(
    closers: impl IntoIterator<Item = F>,
) -> io::Result<()> {
    let mut c = Closer::new();
    for f in closers {
        c.close(f);
    }
    c.finish()
}
