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
use core::fmt;

use crate::config::{Config, Keys};
use crate::error::{Code, Error, Label};
use crate::limits::Limits;
use crate::parser::parse;
use crate::parser::syntax::{DirectiveKind, Entry};
use crate::repeat::Repeatable;
use crate::report::Style;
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
    /// The file or folder doesn't exist.
    NotFound,
    /// Any other problem, in words.
    Other(String),
}

/// What the app tells the loader.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// How far a load may go.
    pub limits: Limits,
    /// The folder `~/` stands for. Without one, a `~/` include is an error.
    pub home: Option<String>,
    /// The only folders includes may read from. `None` allows any folder.
    pub allowed: Option<Vec<String>>,
    /// The keys that may be written more than once in a block, each line
    /// adding to one list.
    pub repeatable: Repeatable,
    /// The keys whose entries a later file replaces whole instead of
    /// merging key by key, by path with labels left out, like
    /// `keybinds.bind`. A new value may then change the entry's shape.
    pub replaced: Vec<String>,
}

/// A loaded config and what it took to load it.
#[derive(Clone, Debug)]
pub struct Loaded {
    /// The merged config.
    pub config: Config,
    /// Problems that didn't stop the load: inside switched-off config, or
    /// keys guessed to be repeatable.
    /// Draw one with `warning.report(&loaded.sources, style)`.
    pub warnings: Vec<Error>,
    /// Every file read, by real path, in the order it was read.
    pub files: Vec<String>,
    /// Every folder a wildcard include looked in, so an app can watch for
    /// new files.
    pub folders: Vec<String>,
    /// The text of every file read, which reports point into.
    pub sources: Sources,
}

/// A load that failed: the error and the files it points into.
#[derive(Clone, Debug)]
pub struct LoadError {
    /// What went wrong.
    pub error: Error,
    /// The text of every file read, which the error points into.
    pub sources: Sources,
}

impl LoadError {
    /// The full report, as [`Error::report`] draws it.
    pub fn report(&self, style: Style) -> String {
        self.error.report(&self.sources, style)
    }
}

/// The full report, in plain text.
impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.report(Style::Plain).trim_end())
    }
}

impl core::error::Error for LoadError {}

/// Loads the file at `path` and everything it includes. The result is all
/// or nothing: any error stops the load.
pub fn load(files: &dyn Files, path: &str, options: &Options) -> Result<Loaded, LoadError> {
    let mut sources = Sources::new();
    match load_into(&mut sources, files, path, options) {
        Ok((config, warnings, files, folders)) => Ok(Loaded {
            config,
            warnings,
            files,
            folders,
            sources,
        }),
        Err(error) => Err(LoadError { error, sources }),
    }
}

/// Loads a file and its includes from the file system, with the default
/// options and `$HOME` as the home folder.
///
/// ```no_run
/// let loaded = match kugi::load_file("/etc/stasis/stasis.kugi") {
///     Ok(loaded) => loaded,
///     // Prints the full report, with the lines it points at.
///     Err(failed) => return eprintln!("{failed}"),
/// };
/// let timeout = loaded.config.get("lock-screen.timeout");
/// let gaming = loaded.config.get("profile.gaming.debounce");
/// ```
#[cfg(feature = "std")]
pub fn load_file(path: &str) -> Result<Loaded, LoadError> {
    load_file_with(path, &Options::from_env())
}

/// Loads a file and its includes from the file system with the app's own
/// options, such as its repeatable keys.
///
/// ```no_run
/// let options = kugi::Options {
///     repeatable: kugi::Repeatable::new(["autostart.once"]),
///     ..kugi::Options::from_env()
/// };
/// let loaded = kugi::load_file_with("/etc/rook/rook.kugi", &options)?;
/// # Ok::<(), kugi::LoadError>(())
/// ```
#[cfg(feature = "std")]
pub fn load_file_with(path: &str, options: &Options) -> Result<Loaded, LoadError> {
    load(&StdFiles, path, options)
}

impl Options {
    /// The default options, with `$HOME` as the home folder.
    #[cfg(feature = "std")]
    pub fn from_env() -> Self {
        Self {
            home: std::env::var("HOME").ok().filter(|home| !home.is_empty()),
            ..Self::default()
        }
    }
}

type Parts = (Config, Vec<Error>, Vec<String>, Vec<String>);

fn load_into(
    sources: &mut Sources,
    files: &dyn Files,
    path: &str,
    options: &Options,
) -> Result<Parts, Error> {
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
        repeatable: options.repeatable.keys.clone(),
    };
    let root = match files.real_path(path) {
        Ok(real) => real,
        Err(error) => return Err(loader.root_error(path, &error)),
    };
    loader.file(path, root, None)?;
    let read = loader.loaded.into_iter().map(|(real, _)| real).collect();
    Ok((loader.config, loader.warnings, read, loader.folders))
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
    /// The app's repeatable keys, and those guessed so far.
    repeatable: Vec<String>,
}

impl Loader<'_> {
    /// Loads one file, applying its settings and includes in order.
    /// `at` is the include that names it, or `None` for the main file.
    fn file(&mut self, name: &str, real: String, at: Option<Span>) -> Result<(), Error> {
        let limits = &self.options.limits;
        if let Some(at) = at {
            self.check_new(&real, at)?;
            if self.stack.len() > limits.include_nesting {
                return Err(limit(
                    at,
                    format!(
                        "includes nest more than {} levels deep",
                        limits.include_nesting
                    ),
                ));
            }
            if self.loaded.len() == limits.files {
                return Err(limit(
                    at,
                    format!("a load reads more than {} files", limits.files),
                ));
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
        let parsed = parse(self.sources, file, limits, &self.options.repeatable)?;
        self.warnings.extend(parsed.warnings);
        for path in parsed.guessed {
            if !self.repeatable.contains(&path) {
                self.repeatable.push(path);
            }
        }
        self.loaded.push((real.clone(), at));
        self.stack.push(real);

        for entry in &parsed.document.entries {
            match entry {
                Entry::Statement(statement) => {
                    let keys = Keys {
                        repeatable: &self.repeatable,
                        replaced: &self.options.replaced,
                    };
                    self.config.apply_statement(statement, keys)?;
                }
                Entry::Directive(directive) if directive.off.is_none() => {
                    if let DirectiveKind::Include {
                        path,
                        path_span,
                        optional,
                    } = &directive.kind
                    {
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
        let watched = self
            .files
            .real_path(folder)
            .unwrap_or_else(|_| folder.to_owned());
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
            let real = self
                .files
                .real_path(&path)
                .map_err(|error| missing(at, &path, &error))?;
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
