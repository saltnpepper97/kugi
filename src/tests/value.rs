use alloc::string::String;

use crate::value::read;
use crate::{Code, Error, Position, Sources, Value, tokenize};

/// Reads the first token of `text` as a value.
fn value(text: &str) -> Result<Value, (Error, Position)> {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    let token = tokenize(&sources, file).unwrap()[0];
    read(&sources, token).map_err(|error| {
        let at = sources.position(error.primary.span);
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
        assert_eq!(error.code, code, "{text}");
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
    assert_eq!(value(&text), Ok(string("Locking soon.\n  Move the mouse to stay.")));
    assert_eq!(value("\"\"\"\n\"\"\""), Ok(string("")));
    assert_eq!(value(&multiline("\tTabbed \\u{1F98E}", "\t")), Ok(string("Tabbed 🦎")));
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
    for (body, indent) in [("  one\n two", "  "), ("\tone\n  two", "\t"), ("  one\n\ttwo", "  ")] {
        let (error, at) = value(&multiline(body, indent)).expect_err(body);
        assert_eq!(error.code, Code::Syntax, "{body:?}");
        assert_eq!(at, Position { line: 3, column: 1 }, "{body:?}");
    }
    let (error, at) = value(&multiline("  ok\n  bad \\q", "  ")).unwrap_err();
    assert_eq!(error.code, Code::BadEscape);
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
        &[("9223372036854775808", 1), ("-9223372036854775809", 1), ("0xffffffffffffffff", 1), ("99999999999999999999999", 1)],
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
