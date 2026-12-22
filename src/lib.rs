//! Core library for the Kugi config language.

#![no_std]

extern crate alloc;

mod config;
mod error;
mod lexer;
mod limits;
mod load;
mod parser;
mod source;
mod text;
mod value;

pub use config::{Config, Data, Item, Table};
pub use error::{Code, Error, Label, Severity};
pub use lexer::{Token, TokenKind, tokenize};
pub use limits::Limits;
pub use load::{FileError, Files, Loaded, Options, load};
pub use parser::{Parsed, parse, syntax};
pub use source::{FileId, Position, Sources, Span};
pub use value::{Color, Value};

#[cfg(test)]
mod tests;
