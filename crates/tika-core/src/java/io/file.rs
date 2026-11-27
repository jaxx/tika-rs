// SPDX-License-Identifier: Apache-2.0

//! `Files.newInputStream` and `Files.createTempFile`/`createTempDirectory`.

use std::collections::hash_map::RandomState;
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::InputStream;

/// Java `Files.newInputStream(path)` (a channel stream): `available()` is
/// the bytes left in the file and `skip` seeks, clamped to the file size.
#[derive(Debug)]
pub struct FileInputStream {
    file: Option<File>,
}

impl FileInputStream {
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(FileInputStream {
            file: Some(File::open(path)?),
        })
    }

    fn file(&mut self) -> io::Result<&mut File> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::other("Stream closed"))
    }
}

impl Read for FileInputStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file()?.read(buf)
    }
}

impl InputStream for FileInputStream {
    fn skip(&mut self, n: i64) -> io::Result<i64> {
        let f = self.file()?;
        let pos = f.stream_position()? as i64;
        let size = f.metadata()?.len() as i64;
        let new_pos = if n > 0 {
            let p = pos.saturating_add(n);
            if p > size { size } else { p }
        } else {
            (pos + n).max(0)
        };
        f.seek(SeekFrom::Start(new_pos as u64))?;
        Ok(new_pos - pos)
    }

    fn available(&mut self) -> io::Result<usize> {
        let f = self.file()?;
        let pos = f.stream_position()?;
        let size = f.metadata()?.len();
        Ok(size.saturating_sub(pos).min(i32::MAX as u64) as usize)
    }

    fn close(&mut self) -> io::Result<()> {
        self.file = None;
        Ok(())
    }
}

/// A random `u64` for temp names (Java uses `SecureRandom`; names need only
/// be unpredictable enough to avoid collisions).
fn random_u64() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut h = RandomState::new().build_hasher();
    h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    h.finish()
}

/// Java `Files.createTempFile(dir, prefix, suffix)`: a new empty file named
/// `prefix + <random> + suffix` in `dir` (default: the system temp dir).
pub fn create_temp_file(dir: Option<&Path>, prefix: &str, suffix: &str) -> io::Result<PathBuf> {
    let dir = dir.map_or_else(std::env::temp_dir, Path::to_path_buf);
    loop {
        let path = dir.join(format!("{prefix}{}{suffix}", random_u64()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

/// Java `Files.createTempDirectory(prefix)`.
pub fn create_temp_directory(prefix: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir();
    loop {
        let path = dir.join(format!("{prefix}{}", random_u64()));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}
