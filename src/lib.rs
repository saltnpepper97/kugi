//! Core library for the Kugi config language.

#![no_std]

extern crate alloc;

mod error;
mod lexer;
mod parser;
mod source;
mod text;
mod value;

pub use error::{Code, Error, Label};
pub use lexer::{Token, TokenKind, tokenize};
pub use parser::{parse, syntax};
pub use source::{FileId, Position, Sources, Span};
pub use value::{Color, Value};

#[cfg(test)]
mod tests;
