//! Files from the file system.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::fs;
use std::io;

use super::{FileError, Files};

/// Reads files from the file system.
#[derive(Clone, Copy, Debug, Default)]
pub struct StdFiles;

impl Files for StdFiles {
    fn read(&self, path: &str) -> Result<Vec<u8>, FileError> {
        fs::read(path).map_err(file_error)
    }

    fn real_path(&self, path: &str) -> Result<String, FileError> {
        let real = fs::canonicalize(path).map_err(file_error)?;
        real.into_os_string()
            .into_string()
            .map_err(|_| FileError::Other(String::from("its real path isn't UTF-8")))
    }

    /// Links count as files when they point at one. Names that aren't
    /// UTF-8 can't be named in Kugi, so they are left out.
    fn list(&self, folder: &str) -> Result<Vec<String>, FileError> {
        let mut names = Vec::new();
        for entry in fs::read_dir(folder).map_err(file_error)? {
            let entry = entry.map_err(file_error)?;
            let is_file = fs::metadata(entry.path()).is_ok_and(|metadata| metadata.is_file());
            if let (true, Ok(name)) = (is_file, entry.file_name().into_string()) {
                names.push(name);
            }
        }
        Ok(names)
    }
}

fn file_error(error: io::Error) -> FileError {
    match error.kind() {
        io::ErrorKind::NotFound => FileError::NotFound,
        _ => FileError::Other(error.to_string()),
    }
}
