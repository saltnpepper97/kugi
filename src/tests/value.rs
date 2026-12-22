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
