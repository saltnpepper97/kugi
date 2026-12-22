//! Reading color tokens.

use alloc::format;

use crate::error::{Code, Error, Label};
use crate::source::Span;

/// A color with an alpha channel, which is opaque unless written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    /// Red, from 0 to 255.
    pub red: u8,
    /// Green, from 0 to 255.
    pub green: u8,
    /// Blue, from 0 to 255.
    pub blue: u8,
    /// Alpha, from 0 for clear to 255 for solid. Colors without one are solid.
    pub alpha: u8,
}

/// Reads `#rrggbb` or `#rrggbbaa`, in either case.
pub(super) fn color(token: &str, span: Span) -> Result<Color, Error> {
    let hex = &token[1..];
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::new(
            Code::Syntax,
            format!("{token} is not a color"),
            Label::new(span),
        )
        .with_hint("colors have six or eight hex digits, like #88c0d0"));
    }
    let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).expect("checked as hex");
    Ok(Color {
        red: byte(0),
        green: byte(2),
        blue: byte(4),
        alpha: if hex.len() == 8 { byte(6) } else { 0xff },
    })
}
