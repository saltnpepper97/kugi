use alloc::string::String;
use alloc::vec::Vec;

use crate::syntax::{Document, Entry, NodeKind};
use crate::{Code, Error, Position, Sources, Value, parse};

fn parse_ok(text: &str) -> Document {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    parse(&sources, file).unwrap()
}

fn parse_err(text: &str) -> (Error, Position) {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    let error = parse(&sources, file).expect_err(text);
    let at = sources.position(error.primary.span);
    (error, at)
}

/// Asserts that each case fails with `code` at its line and column.
fn assert_errors(code: Code, cases: &[(&str, usize, usize)]) {
    for &(text, line, column) in cases {
        let (error, at) = parse_err(text);
        assert_eq!(error.code, code, "{text:?}");
        assert_eq!(at, Position { line, column }, "{text:?}");
    }
}

/// The top-level settings of a document as key and scalar value.
fn settings(document: &Document) -> Vec<(&str, &Value)> {
    document
        .entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Statement(statement) => match &statement.value.kind {
                NodeKind::Scalar(value) => Some((statement.key.name.as_str(), value)),
            },
            Entry::Comment(_) => None,
        })
        .collect()
}

#[test]
fn top_level_settings_are_one_per_line() {
    let document = parse_ok("// idle\nmonitor-media true\n\ndebounce 5s // wait\nmessage \"hi\"\n");
    assert_eq!(
        settings(&document),
        [
            ("monitor-media", &Value::Boolean(true)),
            ("debounce", &Value::Duration(5_000)),
            ("message", &Value::String(String::from("hi"))),
        ],
    );
}

#[test]
fn malformed_settings_are_syntax_errors() {
    assert_errors(
        Code::Syntax,
        &[
            ("debounce\n", 1, 1),        // no value
            ("debounce // soon", 1, 1),  // no value before the comment
            ("a 1, b 2", 1, 4),          // top level uses new lines
            ("bind\"Super+q\" close", 1, 1), // no space before the value
            ("debounce 5s 10s", 1, 13),  // two values
            ("timeout +5", 1, 9),        // leading +
            ("5s", 1, 1),                // no key
        ],
    );
}
