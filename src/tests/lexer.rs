use alloc::vec::Vec;

use crate::{Code, Error, Position, Sources, TokenKind, tokenize};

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
    let at = sources.position(error.primary.span);
    (error, at)
}

// Comments and newlines are kept so tools can rebuild the file; spaces
// and tabs only separate tokens.
#[test]
fn comments_and_newlines_are_kept() {
    use TokenKind::*;
    assert_eq!(
        lex("// idle\n:: include?\n-- lock-screen {\t}, // off\n"),
        [
            (Comment, "// idle"),
            (Newline, "\n"),
            (Directive, "::"),
            (Word, "include"),
            (Question, "?"),
            (Newline, "\n"),
            (Off, "--"),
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
    for word in ["lock_screen", "LockScreen", "lock--screen", "lock-", "lock-Screen"] {
        let (error, at) = lex_error(word);
        assert_eq!(error.code, Code::Syntax, "{word}");
        assert_eq!(at, Position { line: 1, column: 1 }, "{word}");
    }
}

#[test]
fn stray_characters_are_syntax_errors() {
    let (error, at) = lex_error("monitor-media true\nlog-level = warn");
    assert_eq!(error.code, Code::Syntax);
    assert_eq!(at, Position { line: 2, column: 11 });
}
