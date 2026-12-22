//! Loading a file and everything it includes into one config.
//!
//! The loader never touches the file system itself. It asks the app's
//! [`Files`] for what it needs, so the core stays `no_std` and tests can
//! load from memory. With the `std` feature, `StdFiles` reads the file
//! system.

pub(crate) mod path;
#[cfg(feature = "std")]
mod std_files;

#[cfg(feature = "std")]
pub use std_files::StdFiles;

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::config::Config;
use crate::error::{Code, Error, Label};
use crate::limits::Limits;
use crate::parser::parse;
use crate::parser::syntax::{DirectiveKind, Entry};
use crate::source::{FileId, Sources, Span};

/// Where the loader gets files. Paths are Unix paths.
pub trait Files {
    /// The bytes of the file at `path`.
    fn read(&self, path: &str) -> Result<Vec<u8>, FileError>;

    /// The path with every link resolved, so two names for one file
    /// compare equal.
    fn real_path(&self, path: &str) -> Result<String, FileError>;

    /// The names of the files in a folder, leaving out folders.
    fn list(&self, folder: &str) -> Result<Vec<String>, FileError>;
}

/// Why a file couldn't be had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileError {
    NotFound,
    /// Any other problem, in words.
    Other(String),
}

/// What the app tells the loader.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub limits: Limits,
    /// The folder `~/` stands for. Without one, a `~/` include is an error.
    pub home: Option<String>,
    /// The only folders includes may read from. `None` allows any folder.
    pub allowed: Option<Vec<String>>,
}

/// A loaded config and what it took to load it.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub config: Config,
    /// Problems inside switched-off config, which didn't stop the load.
    pub warnings: Vec<Error>,
    /// Every file read, by real path, in the order it was read.
    pub files: Vec<String>,
    /// Every folder a wildcard include looked in, so an app can watch for
    /// new files.
    pub folders: Vec<String>,
}

/// Loads the file at `path` and everything it includes. The result is all
/// or nothing: any error stops the load. Each file read is added to
/// `sources`, so errors can be shown.
pub fn load(
    sources: &mut Sources,
    files: &dyn Files,
    path: &str,
    options: &Options,
) -> Result<Loaded, Error> {
    let mut loader = Loader {
        sources,
        files,
        options,
        allowed: options.allowed.as_ref().map(|folders| {
            folders
                .iter()
                .map(|folder| files.real_path(folder).unwrap_or_else(|_| folder.clone()))
                .collect()
        }),
        stack: Vec::new(),
        loaded: Vec::new(),
        config: Config::default(),
        warnings: Vec::new(),
        folders: Vec::new(),
    };
    let root = match files.real_path(path) {
        Ok(real) => real,
        Err(error) => return Err(loader.root_error(path, &error)),
    };
    loader.file(path, root, None)?;
    Ok(Loaded {
        config: loader.config,
        warnings: loader.warnings,
        files: loader.loaded.into_iter().map(|(real, _)| real).collect(),
        folders: loader.folders,
    })
}

struct Loader<'a> {
    sources: &'a mut Sources,
    files: &'a dyn Files,
    options: &'a Options,
    /// The allowed folders, by real path.
    allowed: Option<Vec<String>>,
    /// The real paths of the files being loaded, outermost first.
    stack: Vec<String>,
    /// Every file loaded so far, by real path, and the include that
    /// loaded it.
    loaded: Vec<(String, Option<Span>)>,
    config: Config,
    warnings: Vec<Error>,
    folders: Vec<String>,
}

impl Loader<'_> {
    /// Loads one file, applying its settings and includes in order.
    /// `at` is the include that names it, or `None` for the main file.
    fn file(&mut self, name: &str, real: String, at: Option<Span>) -> Result<(), Error> {
        let limits = &self.options.limits;
        if let Some(at) = at {
            self.check_new(&real, at)?;
            if self.stack.len() > limits.include_nesting {
                return Err(limit(at, format!("includes nest more than {} levels deep", limits.include_nesting)));
            }
            if self.loaded.len() == limits.files {
                return Err(limit(at, format!("a load reads more than {} files", limits.files)));
            }
        }

        let bytes = match self.files.read(name) {
            Ok(bytes) => bytes,
            Err(error) => {
                return Err(match at {
                    Some(at) => missing(at, name, &error),
                    None => self.root_error(name, &error),
                });
            }
        };
        if bytes.len() > limits.file_size {
            let message = format!("{name} is larger than {} bytes", limits.file_size);
            return Err(match at {
                Some(at) => limit(at, message),
                None => {
                    let file = self.sources.add(name, "");
                    limit(Span::new(file, 0, 0), message)
                }
            });
        }
        let file = self.sources.read(name, &bytes)?;
        let parsed = parse(self.sources, file, limits)?;
        self.warnings.extend(parsed.warnings);
        self.loaded.push((real.clone(), at));
        self.stack.push(real);

        for entry in &parsed.document.entries {
            match entry {
                Entry::Statement(statement) => self.config.apply_statement(statement)?,
                Entry::Directive(directive) if directive.off.is_none() => {
                    if let DirectiveKind::Include { path, path_span, optional } = &directive.kind {
                        self.include(file, path, *path_span, *optional)?;
                    }
                }
                _ => {}
            }
        }
        self.stack.pop();
        Ok(())
    }

    /// Loads what one include names, in place.
    fn include(&mut self, from: FileId, path: &str, at: Span, optional: bool) -> Result<(), Error> {
        let folder = path::folder_of(self.sources.name(from)).to_owned();
        let Ok(resolved) = path::resolve(path, &folder, self.options.home.as_deref()) else {
            return Err(Error::new(
                Code::IncludeMissing,
                format!("{path} needs a home folder, and none was given"),
                Label::new(at),
            )
            .with_hint("the app passes the home folder that ~/ stands for"));
        };

        let Some((folder, pattern)) = path::wildcard(&resolved) else {
            return match self.files.real_path(&resolved) {
                Ok(real) => self.file(&resolved, real, Some(at)),
                Err(FileError::NotFound) if optional => Ok(()),
                Err(error) => {
                    let mut error = missing(at, &resolved, &error);
                    if path::folder_of(&resolved).contains(['*', '?']) {
                        error = error.with_hint("wildcards only work in the last part of a path");
                    }
                    Err(error)
                }
            };
        };

        // No match is fine, and so is a folder that isn't there yet: an
        // app watching it sees files added later.
        let watched = self.files.real_path(folder).unwrap_or_else(|_| folder.to_owned());
        self.check_allowed(&watched, at)?;
        self.folders.push(watched);
        let mut names = match self.files.list(folder) {
            Ok(names) => names,
            Err(FileError::NotFound) => Vec::new(),
            Err(error) => return Err(missing(at, folder, &error)),
        };
        names.retain(|name| path::matches(pattern, name));
        // Byte order of names, so every machine loads matches the same way.
        names.sort();
        for name in names {
            let path = format!("{}/{name}", folder.trim_end_matches('/'));
            let real = self.files.real_path(&path).map_err(|error| missing(at, &path, &error))?;
            self.file(&path, real, Some(at))?;
        }
        Ok(())
    }

    /// Checks that an included file is allowed and wasn't loaded before.
    fn check_new(&self, real: &str, at: Span) -> Result<(), Error> {
        self.check_allowed(real, at)?;
        if self.stack.iter().any(|open| open == real) {
            return Err(Error::new(
                Code::IncludeCycle,
                format!("{real} includes itself"),
                Label::new(at),
            )
            .with_hint("remove one of the includes that lead back to it"));
        }
        if let Some((_, first)) = self.loaded.iter().find(|(loaded, _)| loaded == real) {
            let mut error = Error::new(
                Code::IncludeTwice,
                format!("{real} is already loaded"),
                Label::new(at).with_text("loaded again here"),
            )
            .with_hint("each file loads once, so remove one of the includes");
            if let Some(first) = first {
                error = error.with_related(Label::new(*first).with_text("first loaded here"));
            }
            return Err(error);
        }
        Ok(())
    }

    fn check_allowed(&self, real: &str, at: Span) -> Result<(), Error> {
        let Some(allowed) = &self.allowed else {
            return Ok(());
        };
        if allowed.iter().any(|folder| path::is_inside(real, folder)) {
            return Ok(());
        }
        Err(Error::new(
            Code::IncludeDenied,
            format!("{real} is outside the folders includes may read from"),
            Label::new(at),
        )
        .with_hint(format!("includes may read from {}", allowed.join(", "))))
    }

    /// The main file couldn't be read. There is no include to point at, so
    /// the error points at the start of the file.
    fn root_error(&mut self, name: &str, error: &FileError) -> Error {
        let file = self.sources.add(name, "");
        missing(Span::new(file, 0, 0), name, error)
    }
}

fn missing(at: Span, path: &str, error: &FileError) -> Error {
    let message = match error {
        FileError::NotFound => format!("{path} doesn't exist"),
        FileError::Other(reason) => format!("{path} can't be read: {reason}"),
    };
    Error::new(Code::IncludeMissing, message, Label::new(at))
}

fn limit(at: Span, message: String) -> Error {
    Error::new(Code::Limit, message, Label::new(at))
}
