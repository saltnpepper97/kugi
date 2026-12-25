use alloc::vec::Vec;

use crate::lexer::{TokenKind, tokenize};
use crate::{Code, Error, Position, Sources};

/// Each token's kind and the exact text it covers.
fn lex(text: &str) -> Vec<(TokenKind, &str)> {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    tokenize(&sources, file)
        .unwrap()
        .into_iter()
        .map(|token| (token.kind, &text[token.span.start..token.span.end]))
        .collect()
}

fn lex_error(text: &str) -> (Error, Position) {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    let error = tokenize(&sources, file).unwrap_err();
    let at = sources.position(error.primary().span);
    (error, at)
}

// Comments and newlines are kept so tools can rebuild the file; spaces
// and tabs only separate tokens.
#[test]
fn comments_and_newlines_are_kept() {
    use TokenKind::*;
    assert_eq!(
        lex("// idle\n:: include?\n! lock-screen {\t}, // off\n"),
        [
            (Comment, "// idle"),
            (Newline, "\n"),
            (Directive, "::"),
            (Word, "include"),
            (Question, "?"),
            (Newline, "\n"),
            (Off, "!"),
            (Word, "lock-screen"),
            (LeftBrace, "{"),
            (RightBrace, "}"),
            (Comma, ","),
            (Comment, "// off"),
            (Newline, "\n"),
        ],
    );
}

#[test]
fn keys_are_lowercase_kebab_case() {
    for key in ["lock-screen", "a", "x11", "f2-key", "true", "include"] {
        assert_eq!(lex(key), [(TokenKind::Word, key)]);
    }
    for word in [
        "lock_screen",
        "LockScreen",
        "lock--screen",
        "lock-",
        "lock-Screen",
    ] {
        let (error, at) = lex_error(word);
        assert_eq!(error.code(), Code::Syntax, "{word}");
        assert_eq!(at, Position { line: 1, column: 1 }, "{word}");
    }
}

#[test]
fn stray_characters_are_syntax_errors() {
    let (error, at) = lex_error("monitor-media true\nlog-level = warn");
    assert_eq!(error.code(), Code::Syntax);
    assert_eq!(
        at,
        Position {
            line: 2,
            column: 11
        }
    );
}

#[test]
fn strings_keep_their_quotes_and_escapes_as_written() {
    use TokenKind::*;
    assert_eq!(
        lex(r#"message "say \"hi\"\t" 'C:\temp' """#),
        [
            (Word, "message"),
            (String, r#""say \"hi\"\t""#),
            (RawString, r"'C:\temp'"),
            (String, r#""""#)
        ],
    );
}

#[test]
fn multiline_strings_run_to_the_closing_line() {
    use TokenKind::*;
    let text = "message \"\"\"\n  Locking soon.\n\n    Move the mouse.\n  \"\"\"\nnext";
    let closing = text.rfind("\"\"\"").unwrap() + 3;
    assert_eq!(
        lex(text),
        [
            (Word, "message"),
            (MultilineString, &text[8..closing]),
            (Newline, "\n"),
            (Word, "next")
        ],
    );
}

#[test]
fn bad_strings_are_syntax_errors() {
    let cases = [
        ("a \"open\nb", 1, 3),           // not closed on its line
        ("a 'C:\\temp", 1, 3),           // raw string not closed
        ("a \"x\\", 1, 3),               // backslash at the very end
        ("a \"\"\" text\n\"\"\"", 1, 3), // text on the opening line
        ("a \"\"\"\n text\n", 1, 3),     // multi-line not closed
        ("a \"x\u{7}\"", 1, 5),          // control character
    ];
    for (text, line, column) in cases {
        let (error, at) = lex_error(text);
        assert_eq!(error.code(), Code::Syntax, "{text:?}");
        assert_eq!(at, Position { line, column }, "{text:?}");
    }
}

#[test]
fn number_like_text_is_one_token() {
    let numbers = [
        "42", "-3", "1_000", "0xff", "0o644", "0b1010", "1.5", "-0.25", "80%", "12.5%", "300ms",
        "1h30m", "512KiB", "2GB", "5M",
    ];
    for number in numbers {
        assert_eq!(lex(number), [(TokenKind::Number, number)]);
    }
}

#[test]
fn colors_are_one_token() {
    for color in ["#88c0d0", "#88c0d0cc"] {
        assert_eq!(lex(color), [(TokenKind::Color, color)]);
    }
    let (error, at) = lex_error("debounce 5s # wait first");
    assert_eq!(error.code(), Code::Syntax);
    assert_eq!(
        at,
        Position {
            line: 1,
            column: 13
        }
    );
}
