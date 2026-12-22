//! Reading durations and sizes, the numbers written with units.
//!
//! Units are the problem in a `bad-unit` error: unknown, missing, repeated
//! or out of order. A total beyond a signed 64-bit count of milliseconds
//! or bytes is `out-of-range`, so C and Go can always hold it.

use alloc::format;
use alloc::string::String;

use super::Value;
use super::number::{decimal, syntax};
use crate::error::{Code, Error, Label};
use crate::source::Span;

/// Duration units from largest to smallest, in milliseconds.
const DURATION_UNITS: [(&str, u64); 5] = [
    ("d", 86_400_000),
    ("h", 3_600_000),
    ("m", 60_000),
    ("s", 1_000),
    ("ms", 1),
];

/// Size units, in bytes.
const SIZE_UNITS: [(&str, u64); 9] = [
    ("B", 1),
    ("KB", 1_000),
    ("MB", 1_000_000),
    ("GB", 1_000_000_000),
    ("TB", 1_000_000_000_000),
    ("KiB", 1 << 10),
    ("MiB", 1 << 20),
    ("GiB", 1 << 30),
    ("TiB", 1 << 40),
];

const DURATION_HINT: &str = "duration units are d, h, m, s and ms, like 1h30m";
const SIZE_HINT: &str = "size units are B, KB, MB, GB, TB, KiB, MiB, GiB and TiB";

/// Reads number-like text that has letters after its digits. A unit ending
/// in `B` or `b` makes it a size, and anything else a duration.
pub(super) fn with_unit(
    negative: bool,
    body: &str,
    token: &str,
    span: Span,
) -> Result<Value, Error> {
    let is_size = body
        .trim_end_matches(|c: char| !c.is_ascii_alphabetic())
        .ends_with(['B', 'b']);
    let (kind, example) = if is_size {
        ("size", "1536MiB")
    } else {
        ("duration", "1h30m")
    };
    if negative {
        return Err(syntax(span, format!("{token} is negative"))
            .with_hint(format!("{kind}s are never negative")));
    }
    if body.contains('.') {
        return Err(syntax(span, format!("{token} is not a whole number"))
            .with_hint(format!("{kind}s are whole numbers, like {example}")));
    }

    let parts = Parts {
        body,
        at: 0,
        offset: span.start + token.len() - body.len(),
    };
    if is_size {
        size(parts, token, span)
    } else {
        duration(parts, token, span)
    }
}

fn duration(parts: Parts<'_>, token: &str, span: Span) -> Result<Value, Error> {
    let mut total = 0u64;
    let mut previous: Option<usize> = None;
    for part in parts {
        let digits = if previous.is_some() {
            unpad(part.digits)
        } else {
            part.digits
        };
        let count = decimal(digits, token, span)?;
        if part.unit.is_empty() {
            return Err(bad_unit(
                part.digits_span(span),
                format!("{} has no unit", part.digits),
            )
            .with_hint(DURATION_HINT));
        }
        let Some(rank) = DURATION_UNITS
            .iter()
            .position(|&(unit, _)| unit == part.unit)
        else {
            return Err(unknown_unit(
                &part,
                span,
                "duration",
                &DURATION_UNITS,
                DURATION_HINT,
            ));
        };
        if let Some(previous) = previous.filter(|&previous| rank <= previous) {
            let message = if rank == previous {
                format!("{} appears twice", part.unit)
            } else {
                format!("{} comes after a smaller unit", part.unit)
            };
            return Err(bad_unit(part.unit_span(span), message)
                .with_hint("use each unit once, from largest to smallest, like 1h30m"));
        }
        previous = Some(rank);
        total = count
            .checked_mul(DURATION_UNITS[rank].1)
            .and_then(|ms| total.checked_add(ms))
            .filter(|&total| i64::try_from(total).is_ok())
            .ok_or_else(|| too_large(token, span, "milliseconds"))?;
    }
    Ok(Value::Duration(total))
}

/// Drops the zero padding a later duration part may have, like the 05 in
/// 1h05m. Anything else is left for the digit check to judge.
fn unpad(digits: &str) -> &str {
    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() {
        &digits[digits.len().saturating_sub(1)..]
    } else if trimmed.starts_with(|c: char| c.is_ascii_digit()) {
        trimmed
    } else {
        digits
    }
}

fn size(mut parts: Parts<'_>, token: &str, span: Span) -> Result<Value, Error> {
    let part = parts.next().expect("a size has letters, so it has a part");
    let count = decimal(part.digits, token, span)?;
    if let Some(extra) = parts.next() {
        return Err(bad_unit(
            extra.digits_span(span),
            format!("{token} has more than one unit"),
        )
        .with_hint("a size takes one unit, like 1536MiB"));
    }
    let Some(&(_, bytes)) = SIZE_UNITS.iter().find(|&&(unit, _)| unit == part.unit) else {
        return Err(unknown_unit(&part, span, "size", &SIZE_UNITS, SIZE_HINT));
    };
    count
        .checked_mul(bytes)
        .filter(|&total| i64::try_from(total).is_ok())
        .map(Value::Size)
        .ok_or_else(|| too_large(token, span, "bytes"))
}

/// Splits `1h30m` into `1`/`h` and `30`/`m`. Letters make a unit, and the
/// characters before them are its digits.
struct Parts<'a> {
    body: &'a str,
    at: usize,
    /// Where `body` starts in the file.
    offset: usize,
}

struct Part<'a> {
    digits: &'a str,
    unit: &'a str,
    /// Where the digits start in the file.
    start: usize,
}

impl Part<'_> {
    fn digits_span(&self, span: Span) -> Span {
        Span::new(span.file, self.start, self.start + self.digits.len())
    }

    fn unit_span(&self, span: Span) -> Span {
        let start = self.start + self.digits.len();
        Span::new(span.file, start, start + self.unit.len())
    }
}

impl<'a> Iterator for Parts<'a> {
    type Item = Part<'a>;

    fn next(&mut self) -> Option<Part<'a>> {
        let rest = &self.body[self.at..];
        if rest.is_empty() {
            return None;
        }
        let digits_len = rest
            .find(|c: char| c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let after = &rest[digits_len..];
        let unit_len = after
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(after.len());
        let part = Part {
            digits: &rest[..digits_len],
            unit: &after[..unit_len],
            start: self.offset + self.at,
        };
        self.at += digits_len + unit_len;
        Some(part)
    }
}

fn bad_unit(span: Span, message: String) -> Error {
    Error::new(Code::BadUnit, message, Label::new(span))
}

/// Units are case-sensitive, so a unit that is only wrong in case gets a
/// hint naming the right one.
fn unknown_unit(
    part: &Part<'_>,
    span: Span,
    kind: &str,
    units: &[(&str, u64)],
    hint: &str,
) -> Error {
    let error = bad_unit(
        part.unit_span(span),
        format!("unknown {kind} unit {}", part.unit),
    );
    match units
        .iter()
        .find(|&&(unit, _)| unit.eq_ignore_ascii_case(part.unit))
    {
        Some((unit, _)) => error.with_hint(format!("units are case-sensitive, so write {unit}")),
        None => error.with_hint(hint),
    }
}

fn too_large(token: &str, span: Span, counted_in: &str) -> Error {
    Error::new(
        Code::OutOfRange,
        format!("{token} is too large"),
        Label::new(span),
    )
    .with_hint(format!(
        "it must fit in a signed 64-bit count of {counted_in}"
    ))
}
