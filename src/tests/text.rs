use crate::{Code, Error, Position, Sources};

fn read(bytes: &[u8]) -> (Sources, Result<crate::FileId, Error>) {
    let mut sources = Sources::new();
    let result = sources.read("test.kugi", bytes);
    (sources, result)
}

fn encoding_error_at(bytes: &[u8]) -> Position {
    let (sources, result) = read(bytes);
    let error = result.unwrap_err();
    assert_eq!(error.code(), Code::Encoding);
    sources.position(error.primary().span)
}

#[test]
fn byte_order_mark_at_the_start_is_skipped() {
    let (sources, file) = read(b"\xEF\xBB\xBFdebounce 5s");
    assert_eq!(sources.text(file.unwrap()), "debounce 5s");
}

#[test]
fn crlf_is_read_as_lf() {
    let (sources, file) = read(b"debounce 5s\r\ntimeout 5m\r\n");
    assert_eq!(sources.text(file.unwrap()), "debounce 5s\ntimeout 5m\n");
}

#[test]
fn lone_cr_is_an_encoding_error() {
    let at = encoding_error_at(b"debounce 5s\ntimeout\r5m");
    assert_eq!(at, Position { line: 2, column: 8 });
}

#[test]
fn invalid_utf8_is_an_encoding_error() {
    let at = encoding_error_at(b"debounce 5s\nmessage \"caf\xC3\"");
    assert_eq!(
        at,
        Position {
            line: 2,
            column: 13
        }
    );
}

// Every implementation reports the same line, so the first problem in the
// file wins, whichever kind it is.
#[test]
fn first_encoding_problem_is_reported() {
    let at = encoding_error_at(b"a\rb\n\xFF");
    assert_eq!(at, Position { line: 1, column: 2 });
    let at = encoding_error_at(b"\xFF\na\rb");
    assert_eq!(at, Position { line: 1, column: 1 });
}
