use alloc::string::String;

use crate::lexer::tokenize;
use crate::value::read;
use crate::{Code, Error, Position, Sources, Value};

/// Reads the first token of `text` as a value.
fn value(text: &str) -> Result<Value, (Error, Position)> {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    let token = tokenize(&sources, file).unwrap()[0];
    read(&sources, token).map_err(|error| {
        let at = sources.position(error.primary().span);
        (error, at)
    })
}

fn string(text: &str) -> Value {
    Value::String(String::from(text))
}

/// Asserts that each case fails with `code` at its column on line 1.
fn assert_errors(code: Code, cases: &[(&str, usize)]) {
    for &(text, column) in cases {
        let (error, at) = value(text).expect_err(text);
        assert_eq!(error.code(), code, "{text}");
        assert_eq!(at, Position { line: 1, column }, "{text}");
    }
}

// Choices are never guessed at: only true and false are booleans.
#[test]
fn only_true_and_false_are_booleans() {
    assert_eq!(value("true"), Ok(Value::Boolean(true)));
    assert_eq!(value("false"), Ok(Value::Boolean(false)));
    for choice in ["no", "yes", "off", "never"] {
        assert_eq!(value(choice), Ok(Value::Choice(String::from(choice))));
    }
}

#[test]
fn strings_read_their_escapes() {
    assert_eq!(
        value(r#""say \"hi\" \\ \n\t\u{1F98E}\u{e9}""#),
        Ok(string("say \"hi\" \\ \n\t🦎é")),
    );
    assert_eq!(value(r#""$HOME""#), Ok(string("$HOME")));
}

#[test]
fn raw_strings_have_no_escapes() {
    assert_eq!(value(r"'C:\temp\n'"), Ok(string(r"C:\temp\n")));
}

#[test]
fn bad_escapes_point_at_the_escape() {
    assert_errors(
        Code::BadEscape,
        &[
            (r#""a\q""#, 3),
            (r#""a\u1F""#, 3),
            (r#""a\u{}""#, 3),
            (r#""a\u{1234567}""#, 3),
            (r#""a\u{12""#, 3),
            (r#""a\u{0}""#, 3),
            (r#""a\u{D800}""#, 3),
            (r#""a\u{110000}""#, 3),
        ],
    );
}

/// Wraps `body` lines in a """ string closed at `indent`.
fn multiline(body: &str, indent: &str) -> String {
    alloc::format!("\"\"\"\n{body}\n{indent}\"\"\"")
}

#[test]
fn multiline_strings_remove_the_closing_indentation() {
    let text = multiline("  Locking soon.\n    Move the mouse to stay.", "  ");
    assert_eq!(
        value(&text),
        Ok(string("Locking soon.\n  Move the mouse to stay."))
    );
    assert_eq!(value("\"\"\"\n\"\"\""), Ok(string("")));
    assert_eq!(
        value(&multiline("\tTabbed \\u{1F98E}", "\t")),
        Ok(string("Tabbed 🦎"))
    );
}

// Editors strip trailing spaces, so blank lines never need indentation.
#[test]
fn multiline_blank_lines_become_empty() {
    let text = multiline("  one\n\n \n  two", "  ");
    assert_eq!(value(&text), Ok(string("one\n\n\ntwo")));
}

// Nothing is guessed: a tab never stands in for spaces.
#[test]
fn multiline_lines_must_match_the_closing_indentation() {
    for (body, indent) in [
        ("  one\n two", "  "),
        ("\tone\n  two", "\t"),
        ("  one\n\ttwo", "  "),
    ] {
        let (error, at) = value(&multiline(body, indent)).expect_err(body);
        assert_eq!(error.code(), Code::Syntax, "{body:?}");
        assert_eq!(at, Position { line: 3, column: 1 }, "{body:?}");
    }
    let (error, at) = value(&multiline("  ok\n  bad \\q", "  ")).unwrap_err();
    assert_eq!(error.code(), Code::BadEscape);
    assert_eq!(at, Position { line: 3, column: 7 });
}

#[test]
fn integers_cover_the_signed_64_bit_range() {
    let cases = [
        ("42", 42),
        ("-3", -3),
        ("0", 0),
        ("1_000", 1000),
        ("0xff", 255),
        ("0xFF_ff", 0xffff),
        ("0o644", 0o644),
        ("0b1010", 10),
        ("9223372036854775807", i64::MAX),
        ("-9223372036854775808", i64::MIN),
        ("0x7fff_ffff_ffff_ffff", i64::MAX),
    ];
    for (text, expected) in cases {
        assert_eq!(value(text), Ok(Value::Integer(expected)), "{text}");
    }
    assert_errors(
        Code::OutOfRange,
        &[
            ("9223372036854775808", 1),
            ("-9223372036854775809", 1),
            ("0xffffffffffffffff", 1),
            ("99999999999999999999999", 1),
        ],
    );
}

#[test]
fn floats_have_digits_on_both_sides_of_the_point() {
    assert_eq!(value("1.5"), Ok(Value::Float(1.5)));
    assert_eq!(value("-0.25"), Ok(Value::Float(-0.25)));
    assert_eq!(value("1_000.5"), Ok(Value::Float(1000.5)));
    // A float's whole part may be far beyond any integer.
    assert_eq!(value("100000000000000000000.5"), Ok(Value::Float(1e20)));
    let huge = alloc::format!("{}.0", "9".repeat(400));
    assert_errors(Code::OutOfRange, &[(&huge, 1)]);
}

#[test]
fn malformed_numbers_are_syntax_errors() {
    assert_errors(
        Code::Syntax,
        &[
            ("007", 1),
            ("0_1", 1),
            ("1__000", 1),
            ("1_", 1),
            ("-0xff", 1),
            ("0x", 1),
            ("0xfg", 1),
            ("0b102", 1),
            ("1.", 1),
            ("1.2.3", 1),
            ("1.5_0", 1),
            ("01.5", 1),
        ],
    );
}

#[test]
fn durations_are_whole_milliseconds() {
    let cases = [
        ("300ms", 300),
        ("5s", 5_000),
        ("5m", 300_000),
        ("1h30m", 5_400_000),
        ("2d", 172_800_000),
        ("1d2h3m4s5ms", 93_784_005),
        ("90m", 5_400_000),
        ("0s", 0),
        ("1_000ms", 1_000),
    ];
    for (text, ms) in cases {
        assert_eq!(value(text), Ok(Value::Duration(ms)), "{text}");
    }
}

#[test]
fn sizes_are_whole_bytes() {
    let cases = [
        ("0B", 0),
        ("512B", 512),
        ("2KB", 2_000),
        ("2GB", 2_000_000_000),
        ("1TB", 1_000_000_000_000),
        ("512KiB", 524_288),
        ("1MiB", 1_048_576),
        ("1GiB", 1_073_741_824),
        ("1TiB", 1_099_511_627_776),
    ];
    for (text, bytes) in cases {
        assert_eq!(value(text), Ok(Value::Size(bytes)), "{text}");
    }
}

// bad-unit points at the unit, or at the digits that lack one.
#[test]
fn unit_mistakes_are_bad_unit_errors() {
    assert_errors(
        Code::BadUnit,
        &[
            ("5M", 2),
            ("5x", 2),
            ("1h30", 3),
            ("5m1h", 4),
            ("1m1m", 4),
            ("1s1ms1s", 7),
            ("5kb", 2),
            ("1GiB512MiB", 5),
        ],
    );
}

#[test]
fn malformed_durations_and_sizes_are_syntax_errors() {
    assert_errors(
        Code::Syntax,
        &[
            ("1.5h", 1),
            ("1.5GB", 1),
            ("-5m", 1),
            ("-2GB", 1),
            ("05m", 1),
            ("0X1F", 1),
        ],
    );
}

// Later parts may be zero-padded like a clock; the first part follows the
// usual no-leading-zero rule.
#[test]
fn later_duration_parts_may_be_zero_padded() {
    for (text, ms) in [
        ("1h05m", 3_900_000),
        ("2m03s", 123_000),
        ("1h00m", 3_600_000),
        ("1s005ms", 1_005),
    ] {
        assert_eq!(value(text), Ok(Value::Duration(ms)), "{text}");
    }
}

// Durations and sizes fit a signed 64-bit count, so C and Go can hold them.
#[test]
fn durations_and_sizes_fit_in_64_bits() {
    assert_eq!(
        value("106751991167d"),
        Ok(Value::Duration(9_223_372_036_828_800_000))
    );
    assert_errors(
        Code::OutOfRange,
        &[
            ("106751991168d", 1),
            ("9223372036854775s808ms", 1),
            ("8388608TiB", 1),
            ("99999999999999999999B", 1),
        ],
    );
}

// The spec calls out 5M: units are case-sensitive, and the hint says how.
#[test]
fn wrong_case_units_name_the_right_unit() {
    for (text, unit) in [("5M", "m"), ("5MS", "ms"), ("5kb", "KB"), ("5gib", "GiB")] {
        let (error, _) = value(text).expect_err(text);
        assert_eq!(error.code(), Code::BadUnit, "{text}");
        let hint = alloc::format!("units are case-sensitive, so write {unit}");
        assert_eq!(error.hint(), Some(hint.as_str()), "{text}");
    }
}

#[test]
fn percents_are_fractions() {
    let cases = [
        ("80%", 0.8),
        ("80.5%", 0.805),
        ("12.5%", 0.125),
        ("0%", 0.0),
        ("150%", 1.5),
        ("1_000%", 10.0),
    ];
    for (text, fraction) in cases {
        assert_eq!(value(text), Ok(Value::Percent(fraction)), "{text}");
    }
    assert_errors(
        Code::Syntax,
        &[("-5%", 1), ("5.%", 1), ("5x%", 1), ("05%", 1)],
    );
}

// Parsing 33.333 and dividing by 100 gives 0.33332999999999996, and 0.7
// gives 0.006999999999999999. Every implementation must land on the float
// nearest the written decimal, so the point is moved before parsing.
#[test]
fn percents_round_once() {
    assert_eq!(value("33.333%"), Ok(Value::Percent(0.33333)));
    assert_eq!(value("0.7%"), Ok(Value::Percent(0.007)));
}

#[test]
fn colors_are_opaque_unless_alpha_is_written() {
    use crate::Color;
    let color = |red, green, blue, alpha| {
        Ok(Value::Color(Color {
            red,
            green,
            blue,
            alpha,
        }))
    };
    assert_eq!(value("#88c0d0"), color(0x88, 0xc0, 0xd0, 0xff));
    assert_eq!(value("#88C0D0CC"), color(0x88, 0xc0, 0xd0, 0xcc));
    assert_errors(
        Code::Syntax,
        &[("#fff", 1), ("#88c0d0c", 1), ("#88c0dz", 1)],
    );
}
