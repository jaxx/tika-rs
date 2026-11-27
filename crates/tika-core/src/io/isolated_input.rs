// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.io.IsolatedInput`.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::config::TempLimits;
use crate::io::TemporaryResources;
use crate::io::filename_utils::get_suffix_from_path;
use crate::java::io::create_temp_directory;
use crate::metadata::{Metadata, http_headers, tika_core_properties};
use crate::mime::{MediaType, MimeTypes};
use crate::parser::ParseContext;

/// Above this a copy costs more than it is worth; a symbolic link is used
/// instead.
const MAX_SMALL_COPY: u64 = 64 * 1024 * 1024;

static EXTENSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A(?:\.[A-Za-z0-9]{1,16})?\z").expect("valid regex"));

/// How the document is put in place, in the order tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    HardLink,
    SmallCopy,
    SymbolicLink,
    Copy,
}

impl Placement {
    /// `Placement.values()`.
    pub const VALUES: [Placement; 4] = [
        Placement::HardLink,
        Placement::SmallCopy,
        Placement::SymbolicLink,
        Placement::Copy,
    ];
}

/// A document under a fixed name in a directory of its own, for handing
/// to an external program or a library that opens files by path.
///
/// The file is a hard link where the file system allows one; else a copy
/// if the document is small, a symbolic link if it is large, and a copy if
/// neither link can be made. A copy is charged to the context's
/// `TempBytesBudget`. Closing (or dropping) removes the directory and
/// whatever the reader left in it; the source keeps its content.
#[derive(Debug)]
pub struct IsolatedInput {
    dir: PathBuf,
    path: PathBuf,
    /// Holds a copy's charge.
    charge: TemporaryResources,
    closed: bool,
}

impl IsolatedInput {
    /// `of(source, context)`: no extension.
    pub fn of(source: &Path, context: &ParseContext) -> io::Result<Self> {
        Self::with_extension(source, "", context)
    }

    /// `of(source, metadata, context)`: the file gets an extension of the
    /// media type Tika gave the document, since some readers need one: the
    /// document's own extension if it is one of that type's, else the
    /// type's usual one.
    pub fn of_metadata(
        source: &Path,
        metadata: &Metadata,
        context: &ParseContext,
    ) -> io::Result<Self> {
        Self::with_extension(source, &extension_for(metadata), context)
    }

    /// `of(source, extension, context)`: `extension` is appended to the
    /// fixed name. Panics (Java: `IllegalArgumentException`) if it is not
    /// empty or a dot and 1-16 ASCII letters/digits.
    pub fn with_extension(
        source: &Path,
        extension: &str,
        context: &ParseContext,
    ) -> io::Result<Self> {
        if !EXTENSION.is_match(extension) {
            panic!("not a file extension: {extension}");
        }
        Self::with_placements(source, extension, context, &Placement::VALUES)
    }

    /// Package-private in Java (tests pick the placements).
    #[doc(hidden)]
    pub fn with_placements(
        source: &Path,
        extension: &str,
        context: &ParseContext,
        placements: &[Placement],
    ) -> io::Result<Self> {
        let dir = create_temp_directory("tika-input-")?;
        let target = dir.join(format!("input{extension}"));
        let charge = TemporaryResources::new();
        TempLimits::apply_to_resources(Some(&charge), Some(context));
        // the file itself, not a link to it
        let placed = source
            .canonicalize()
            .and_then(|real| place(&real, &target, &charge, placements));
        if let Err(e) = placed {
            let _ = std::fs::remove_dir_all(&dir);
            release(&charge, &dir);
            return Err(e);
        }
        Ok(IsolatedInput {
            dir,
            path: target,
            charge,
            closed: false,
        })
    }

    /// The document, as an absolute path.
    pub fn get_path(&self) -> &Path {
        &self.path
    }

    /// Remove the directory (links are not followed) and return the
    /// copy's charge. Failures are logged. Idempotent; also run on drop.
    pub fn close(&mut self) {
        if std::mem::replace(&mut self.closed, true) {
            return;
        }
        if let Err(e) = std::fs::remove_dir_all(&self.dir) {
            log::warn!("couldn't delete {}: {e}", self.dir.display());
        }
        release(&self.charge, &self.dir);
    }
}

impl Drop for IsolatedInput {
    fn drop(&mut self) {
        self.close();
    }
}

/// `extensionFor(metadata)` (package-private in Java).
fn extension_for(metadata: &Metadata) -> String {
    let Some(t) = metadata
        .get(&*http_headers::CONTENT_TYPE)
        .and_then(MediaType::parse)
    else {
        return String::new();
    };
    let registered = match MimeTypes::get_default_mime_types()
        .get_registered_mime_type(&t.base_type().to_string())
    {
        Ok(Some(r)) => r,
        _ => return String::new(),
    };
    // Java: String.valueOf(null) is "null", which has no suffix
    let own = get_suffix_from_path(
        metadata
            .get(&*tika_core_properties::RESOURCE_NAME_KEY)
            .unwrap_or("null"),
    );
    if registered
        .get_extensions()
        .iter()
        .any(|known| known.eq_ignore_ascii_case(own) && EXTENSION.is_match(own))
    {
        return own.to_string();
    }
    let extension = registered.get_extension();
    if EXTENSION.is_match(extension) {
        extension.to_string()
    } else {
        String::new()
    }
}

fn place(
    source: &Path,
    target: &Path,
    charge: &TemporaryResources,
    placements: &[Placement],
) -> io::Result<()> {
    let mut last = None;
    for &placement in placements {
        let r = match placement {
            Placement::HardLink => std::fs::hard_link(source, target),
            Placement::SmallCopy => match std::fs::metadata(source) {
                Ok(m) if m.len() > MAX_SMALL_COPY => continue,
                Ok(_) => copy(source, target, charge),
                Err(e) => Err(e),
            },
            Placement::SymbolicLink => symlink(source, target),
            Placement::Copy => copy(source, target, charge),
        };
        match r {
            Ok(()) => return Ok(()),
            // another file system, a file this user may not link to, no
            // links here
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| io::Error::other(format!("no way to place {}", source.display()))))
}

#[cfg(unix)]
fn symlink(source: &Path, target: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

#[cfg(windows)]
fn symlink(source: &Path, target: &Path) -> io::Result<()> {
    std::os::windows::fs::symlink_file(source, target)
}

#[cfg(not(any(unix, windows)))]
fn symlink(_source: &Path, _target: &Path) -> io::Result<()> {
    // Java: UnsupportedOperationException, wrapped in an IOException
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "symbolic links are not supported",
    ))
}

fn copy(source: &Path, target: &Path, charge: &TemporaryResources) -> io::Result<()> {
    let r = (|| {
        let mut os = charge.new_output_stream(target)?;
        io::copy(&mut File::open(source)?, &mut os)?;
        os.close()
    })();
    if r.is_err() {
        // leave nothing for the next placement to trip on (a failing
        // delete replaces the copy's error, as in Java)
        charge.delete_temp_file(target)?;
    }
    r
}

fn release(charge: &TemporaryResources, dir: &Path) {
    if let Err(e) = charge.close() {
        log::warn!(
            "couldn't release the temp charge for {}: {e}",
            dir.display()
        );
    }
}
