//! Reading number tokens.
//!
//! A malformed number is a `syntax` error. A number written correctly but
//! too big for a signed 64-bit integer, or for a finite float, is
//! `out-of-range`.

use alloc::format;
use alloc::string::String;

use super::{Value, unit};
use crate::error::{Code, Error, Label};
use crate::source::Span;

/// Reads number-like token text into the value it was written as.
pub(super) fn number(token: &str, span: Span) -> Result<Value, Error> {
    let (negative, body) = match token.strip_prefix('-') {
        Some(body) => (true, body),
        None => (false, token),
    };
    if let Some(number) = body.strip_suffix('%') {
        percent(negative, number, token, span)
    } else if let Some(radix) = radix_prefix(body) {
        based(negative, &body[2..], radix, token, span)
    } else if body.starts_with("0X") || body.starts_with("0O") {
        Err(syntax(span, format!("{token} is not a number"))
            .with_hint("write the prefix in lowercase, like 0xff"))
    } else if body.contains(|c: char| c.is_ascii_alphabetic()) {
        unit::with_unit(negative, body, token, span)
    } else if body.contains('.') {
        float(token, body, span)
    } else {
        integer(negative, body, token, span)
    }
}

/// The radix a `0x`, `0o` or `0b` prefix asks for.
fn radix_prefix(body: &str) -> Option<u32> {
    match body.get(..2) {
        Some("0x") => Some(16),
        Some("0o") => Some(8),
        Some("0b") => Some(2),
        _ => None,
    }
}

fn integer(negative: bool, body: &str, token: &str, span: Span) -> Result<Value, Error> {
    let magnitude = decimal(body, token, span)?;
    signed(negative, magnitude)
        .map(Value::Integer)
        .ok_or_else(|| too_big(token, span))
}

/// A `0x`, `0o` or `0b` integer: digits of its radix in groups joined by
/// single underscores.
fn based(
    negative: bool,
    digits: &str,
    radix: u32,
    token: &str,
    span: Span,
) -> Result<Value, Error> {
    if negative {
        return Err(syntax(span, format!("{token} is not a number"))
            .with_hint("write negative numbers in decimal, like -255"));
    }
    let well_formed = digits
        .split('_')
        .all(|group| !group.is_empty() && group.chars().all(|c| c.is_digit(radix)));
    if !well_formed {
        return Err(syntax(span, format!("{token} is not a number")));
    }
    digits
        .chars()
        .filter(|&c| c != '_')
        .try_fold(0u64, |value, c| {
            value
                .checked_mul(u64::from(radix))?
                .checked_add(u64::from(c.to_digit(radix)?))
        })
        .and_then(|value| signed(false, value))
        .map(Value::Integer)
        .ok_or_else(|| too_big(token, span))
}

/// A float: decimal digits, a point, then plain digits.
fn float(token: &str, body: &str, span: Span) -> Result<Value, Error> {
    let (whole, fraction) = body.split_once('.').expect("caller checked for a point");
    check_decimal(whole, token, span)?;
    if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return Err(syntax(span, format!("{token} is not a number"))
            .with_hint("floats have plain digits on both sides of the point, like 1.5"));
    }
    let plain: String = token.chars().filter(|&c| c != '_').collect();
    // Rust's parse is correctly rounded, like every implementation's must be.
    match plain.parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(Value::Float(value)),
        _ => Err(Error::new(
            Code::OutOfRange,
            format!("{token} is too large for a float"),
            Label::new(span),
        )),
    }
}

/// A percent as a fraction, so `80.5%` is 0.805. The decimal point is
/// moved in the text and the result parsed once: dividing by 100 after
/// parsing rounds twice and can land on a different float.
fn percent(negative: bool, number: &str, token: &str, span: Span) -> Result<Value, Error> {
    if negative {
        return Err(
            syntax(span, format!("{token} is negative")).with_hint("percents are never negative")
        );
    }
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    check_decimal(whole, token, span)?;
    let point_ok = !number.contains('.')
        || (!fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit()));
    if !point_ok {
        return Err(syntax(span, format!("{token} is not a number"))
            .with_hint("write a percent like 80% or 12.5%"));
    }
    let digits: String = whole
        .chars()
        .filter(|&c| c != '_')
        .chain(fraction.chars())
        .collect();
    let exact = format!("{digits}e-{}", fraction.len() + 2);
    match exact.parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(Value::Percent(value)),
        _ => Err(Error::new(
            Code::OutOfRange,
            format!("{token} is too large for a float"),
            Label::new(span),
        )),
    }
}

/// The value of decimal digits written as the spec allows. A value that
/// doesn't fit in a `u64` is `out-of-range`; the caller may have a
/// smaller limit.
pub(super) fn decimal(digits: &str, token: &str, span: Span) -> Result<u64, Error> {
    check_decimal(digits, token, span)?;
    digits
        .bytes()
        .filter(|&b| b != b'_')
        .try_fold(0u64, |value, b| {
            value.checked_mul(10)?.checked_add(u64::from(b - b'0'))
        })
        .ok_or_else(|| too_big(token, span))
}

/// Checks decimal digits as the spec writes them: `0`, or digits with no
/// leading zero, in groups joined by single underscores.
fn check_decimal(digits: &str, token: &str, span: Span) -> Result<(), Error> {
    let well_formed = !digits.is_empty()
        && digits
            .split('_')
            .all(|group| !group.is_empty() && group.bytes().all(|b| b.is_ascii_digit()));
    if !well_formed {
        let hint = if digits.contains('_') {
            "underscores go between digits, like 1_000"
        } else {
            "write a number with digits, like 42"
        };
        return Err(syntax(span, format!("{token} is not a number")).with_hint(hint));
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return Err(syntax(span, format!("{token} has a leading zero"))
            .with_hint("numbers start with 0 only when they are 0"));
    }
    Ok(())
}

/// The signed value of a magnitude, if it fits in an `i64`.
fn signed(negative: bool, magnitude: u64) -> Option<i64> {
    if negative {
        0i64.checked_sub_unsigned(magnitude)
    } else {
        i64::try_from(magnitude).ok()
    }
}

pub(super) fn syntax(span: Span, message: String) -> Error {
    Error::new(Code::Syntax, message, Label::new(span))
}

pub(super) fn too_big(token: &str, span: Span) -> Error {
    Error::new(
        Code::OutOfRange,
        format!("{token} doesn't fit in a signed 64-bit integer"),
        Label::new(span),
    )
}
