mod config;
#[cfg(feature = "serde")]
mod de;
mod error;
mod fmt;
mod lexer;
mod load;
mod parser;
mod report;
mod source;
#[cfg(all(feature = "std", unix))]
mod std_files;
mod text;
mod value;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::{FileError, Files};

/// Files held in memory, for loading without a file system. Links map a
/// path to the path it points at.
#[derive(Default)]
pub(crate) struct MemoryFiles {
    files: BTreeMap<String, String>,
    links: BTreeMap<String, String>,
}

impl MemoryFiles {
    pub(crate) fn with(mut self, path: &str, text: &str) -> Self {
        self.files.insert(String::from(path), String::from(text));
        self
    }

    pub(crate) fn link(mut self, path: &str, target: &str) -> Self {
        self.links.insert(String::from(path), String::from(target));
        self
    }

    fn follow<'a>(&'a self, path: &'a str) -> &'a str {
        self.links.get(path).map_or(path, String::as_str)
    }

    fn is_folder(&self, path: &str) -> bool {
        self.files.keys().any(|file| {
            file.strip_prefix(path)
                .is_some_and(|rest| rest.starts_with('/'))
        })
    }
}

impl Files for MemoryFiles {
    fn read(&self, path: &str) -> Result<Vec<u8>, FileError> {
        let text = self
            .files
            .get(self.follow(path))
            .ok_or(FileError::NotFound)?;
        Ok(text.clone().into_bytes())
    }

    fn real_path(&self, path: &str) -> Result<String, FileError> {
        let real = self.follow(path);
        if self.files.contains_key(real) || self.is_folder(real) {
            Ok(String::from(real))
        } else {
            Err(FileError::NotFound)
        }
    }

    fn list(&self, folder: &str) -> Result<Vec<String>, FileError> {
        if !self.is_folder(folder) {
            return Err(FileError::NotFound);
        }
        let prefix = alloc::format!("{folder}/");
        let names = self
            .files
            .keys()
            .chain(self.links.keys())
            .filter_map(|path| path.strip_prefix(&prefix));
        Ok(names
            .filter(|name| !name.contains('/'))
            .map(String::from)
            .collect())
    }
}
