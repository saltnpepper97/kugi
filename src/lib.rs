//! Kugi is a small, strict config language for system software. Each line
//! is a name followed by its value, values carry their type in how they're
//! written, and a file means the same thing in every language.
//!
//! ```kugi
//! :: version 1
//!
//! debounce 5s
//! inhibit-apps ["mpv", "firefox*"]
//!
//! lock-screen {
//!   timeout 5m
//!   command "loginctl lock-session"
//! }
//! ```
//!
//! # Loading
//!
//! `load_file` reads a file and its includes, merges them into one
//! [`Config`] and reports every file it read. The result is all or
//! nothing: on any error the app keeps its old config. An app names its
//! repeatable keys, and the keys later files replace whole, in
//! [`Options`].
//!
//! ```
//! use kugi::{Data, Value};
//!
//! # let folder = std::env::temp_dir().join(format!("kugi-doc-{}", std::process::id()));
//! # std::fs::create_dir_all(&folder).unwrap();
//! # let path = folder.join("stasis.kugi");
//! # std::fs::write(&path, ":: version 1\ninhibit-apps \"mpv\"\ninhibit-apps \"zoom\"\nlock-screen { timeout 5m }\n").unwrap();
//! # let path = path.to_str().unwrap();
//! let options = kugi::Options {
//!     repeatable: kugi::Repeatable::new(["inhibit-apps"]),
//!     ..kugi::Options::from_env()
//! };
//! let loaded = match kugi::load_file_with(path, &options) {
//!     Ok(loaded) => loaded,
//!     // Prints the full report, with the file, line and a hint.
//!     Err(failed) => return eprintln!("{failed}"),
//! };
//!
//! let timeout = loaded.config.get("lock-screen.timeout").unwrap();
//! assert_eq!(timeout.data, Data::Value(Value::Duration(300_000)));
//!
//! let apps = loaded.config.get("inhibit-apps").unwrap();
//! assert!(matches!(&apps.data, Data::List(items) if items.len() == 2));
//! # std::fs::remove_dir_all(&folder).unwrap();
//! ```
//!
//! # Features
//!
//! - `std`, on by default: loading files from the file system. Without
//!   it, Kugi parses in `no_std` with `alloc`, and [`load`] reads through
//!   the app's own [`Files`].
//! - `serde`: `from_file` and `Loaded::deserialize` read a config
//!   into the app's own types, with each error pointing at the line that
//!   set the value.
//!
//! The [spec](https://github.com/saltnpepper97/kugi/blob/main/docs/spec.md)
//! covers every rule of the language.

#![no_std]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

mod config;
#[cfg(feature = "serde")]
mod de;
mod error;
mod fmt;
mod lexer;
mod limits;
mod load;
mod parser;
mod repeat;
mod report;
mod source;
mod text;
mod value;

pub use config::{Config, Data, Item, PathError, PathErrorKind, Table};
#[cfg(all(feature = "serde", feature = "std"))]
pub use de::{from_file, from_file_with};
pub use error::{Code, Error, Label, Severity};
pub use fmt::{WIDTH, format};
pub use limits::Limits;
pub use load::{FileError, Files, LoadError, Loaded, Options, load};
#[cfg(feature = "std")]
pub use load::{StdFiles, load_file, load_file_with};
pub use repeat::Repeatable;
pub use report::Style;
pub use source::{FileId, Position, Sources, Span};
pub use value::{Color, Value};

#[cfg(test)]
mod tests;
