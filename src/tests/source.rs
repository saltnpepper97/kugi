use crate::{Position, Sources, Span};

fn position_of(text: &str, offset: usize) -> Position {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    sources.position(Span::new(file, offset, offset))
}

fn at(line: usize, column: usize) -> Position {
    Position { line, column }
}

#[test]
fn lines_and_columns_count_from_one() {
    assert_eq!(position_of("debounce 5s\ntimeout 5m", 0), at(1, 1));
    assert_eq!(position_of("debounce 5s\ntimeout 5m", 9), at(1, 10));
    assert_eq!(position_of("debounce 5s\ntimeout 5m", 12), at(2, 1));
}

// Every implementation must report the same column, whatever its string
// encoding, so columns count characters.
#[test]
fn columns_count_characters_not_bytes() {
    let text = "message \"café\" 5M";
    assert_eq!(position_of(text, text.find("5M").unwrap()), at(1, 16));
}

// CRLF is read as LF, so CRLF files report the same lines as LF files.
#[test]
fn crlf_lines_match_lf_lines() {
    let text = "debounce 5s\r\ntimeout 5M";
    assert_eq!(position_of(text, text.find("5M").unwrap()), at(2, 9));
}
