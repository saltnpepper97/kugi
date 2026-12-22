//! Core library for the Kugi config language.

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
pub use lexer::{Token, TokenKind, tokenize};
pub use limits::Limits;
pub use load::{FileError, Files, LoadError, Loaded, Options, load};
#[cfg(feature = "std")]
pub use load::{StdFiles, load_file, load_file_with};
pub use parser::{Parsed, parse, syntax};
pub use repeat::Repeatable;
pub use report::Style;
pub use source::{FileId, Position, Sources, Span};
pub use value::{Color, Value};

#[cfg(test)]
mod tests;
