// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.mime.MimeTypesFactory`.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use crate::error::Result;
use crate::mime::{MimeTypes, MimeTypesReader};

/// The bundled `tika-mimetypes.xml`.
pub const TIKA_MIMETYPES_XML: &str = include_str!("../../resources/tika-mimetypes.xml");

/// Builds `MimeTypes` from mime-types XML documents.
#[derive(Debug)]
pub struct MimeTypesFactory;

impl MimeTypesFactory {
    /// Java's system property naming an extra custom mime-types file.
    pub const CUSTOM_MIMES_SYS_PROP: &'static str = "tika.custom-mimetypes";
    /// The environment variable that stands for it here.
    pub const CUSTOM_MIMES_ENV_VAR: &'static str = "TIKA_CUSTOM_MIMETYPES";

    /// `create()`: an empty database.
    pub fn create() -> MimeTypes {
        MimeTypes::new()
    }

    /// `create(InputStream...)`: reads each document in order (later ones
    /// may extend earlier types), then indexes the magics.
    pub fn create_from<R: Read>(streams: impl IntoIterator<Item = R>) -> Result<MimeTypes> {
        let mut types = MimeTypes::new();
        let mut reader = MimeTypesReader::new(&mut types);
        for stream in streams {
            reader.read(stream)?;
        }
        types.init();
        Ok(types)
    }

    /// `create(URL...)` for local files: every file is opened before any
    /// is read, as Java does.
    pub fn create_from_paths<P: AsRef<Path>>(paths: &[P]) -> Result<MimeTypes> {
        let files = paths
            .iter()
            .map(File::open)
            .collect::<io::Result<Vec<_>>>()?;
        Self::create_from(files)
    }

    /// `create(String filePath)`: a bundled resource. Only
    /// `tika-mimetypes.xml` is bundled; any other name is not found.
    pub fn create_resource(file_path: &str) -> Result<MimeTypes> {
        Self::create_from([Self::resource(file_path)?])
    }

    fn resource(file_path: &str) -> io::Result<&'static [u8]> {
        match file_path {
            "tika-mimetypes.xml" => Ok(TIKA_MIMETYPES_XML.as_bytes()),
            _ => Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Resource not found: {file_path}"),
            )),
        }
    }

    /// `create(coreFilePath, extensionFilePath, classLoader)` without a
    /// class path: the bundled core file, then `custom` if given (Java's
    /// `tika.custom-mimetypes` file). A missing custom file is an error.
    pub fn create_with_custom(core_file_path: &str, custom: Option<&Path>) -> Result<MimeTypes> {
        let core = Self::resource(core_file_path)?;
        let mut streams: Vec<Box<dyn Read>> = vec![Box::new(core)];
        if let Some(path) = custom {
            if !path.exists() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "Specified custom mimetypes file not found: {}",
                        path.display()
                    ),
                )
                .into());
            }
            log::debug!("Loaded external custom mimetypes file: {}", path.display());
            streams.push(Box::new(File::open(path)?));
        }
        Self::create_from(streams)
    }

    /// What `MimeTypes::get_default_mime_types` loads: the bundled
    /// `tika-mimetypes.xml` and the file named by `TIKA_CUSTOM_MIMETYPES`.
    pub fn create_default() -> Result<MimeTypes> {
        let custom = std::env::var_os(Self::CUSTOM_MIMES_ENV_VAR);
        Self::create_with_custom("tika-mimetypes.xml", custom.as_deref().map(Path::new))
    }
}
