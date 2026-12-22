//! Core library for the Kugi config language.

#![no_std]

extern crate alloc;

mod error;
mod source;
mod text;

pub use error::{Code, Error, Label};
pub use source::{FileId, Position, Sources, Span};

#[cfg(test)]
mod tests;
