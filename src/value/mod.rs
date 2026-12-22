//! What a value token means.
//!
//! The lexer found where each value starts and ends. This step reads its
//! text into a typed value, and each value keeps the type it was written
//! as.

mod color;
mod number;
mod string;
mod unit;

use alloc::string::String;

pub use color::Color;

use crate::error::{Code, Error, Label};
use crate::lexer::{Token, TokenKind};
use crate::source::Sources;

/// A single value, typed by how it was written.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Text, from a quoted, raw or multi-line string.
    String(String),
    /// A whole number.
    Integer(i64),
    /// Always finite.
    Float(f64),
    /// `true` or `false`.
    Boolean(bool),
    /// Whole milliseconds, at most `i64::MAX`.
    Duration(u64),
    /// Whole bytes, at most `i64::MAX`.
    Size(u64),
    /// A fraction, so `80%` is 0.8. Never negative.
    Percent(f64),
    /// A color, like `#88c0d0`.
    Color(Color),
    /// An unquoted word other than `true` or `false`, such as `warn`.
    Choice(String),
}

/// Reads the value a token holds.
pub(crate) fn read(sources: &Sources, token: Token) -> Result<Value, Error> {
    let span = token.span;
    let text = &sources.text(span.file)[span.start..span.end];
    match token.kind {
        TokenKind::Word => Ok(match text {
            "true" => Value::Boolean(true),
            "false" => Value::Boolean(false),
            _ => Value::Choice(text.into()),
        }),
        TokenKind::Number => number::number(text, span),
        TokenKind::Color => color::color(text, span).map(Value::Color),
        TokenKind::String => string::basic(text, span).map(Value::String),
        TokenKind::MultilineString => string::multiline(text, span).map(Value::String),
        TokenKind::RawString => Ok(Value::String(string::raw(text).into())),
        _ => Err(Error::new(
            Code::Syntax,
            "expected a value",
            Label::new(span),
        )),
    }
}
