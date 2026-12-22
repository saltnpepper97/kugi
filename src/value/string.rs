//! Reading string tokens.

use alloc::format;
use alloc::string::String;

use crate::error::{Code, Error, Label};
use crate::source::{FileId, Span};

const ESCAPES: &str = r#"escapes are \" \\ \n \t and \u{…}"#;

/// The text of a `"…"` token, with its escapes read.
pub(super) fn basic(token: &str, span: Span) -> Result<String, Error> {
    unescape(&token[1..token.len() - 1], span.file, span.start + 1)
}

/// The text of a `"""` token. The closing line's indentation is removed
/// from every line, and each line must start with exactly that
/// indentation. Lines with only spaces and tabs become empty. Escapes are
/// read after the indentation is gone.
pub(super) fn multiline(token: &str, span: Span) -> Result<String, Error> {
    // The lexer ends the token at a closing line made of indentation and
    // """, after an opening line that ends in a newline.
    let body_start = token.find('\n').expect("opening line ends in a newline") + 1;
    let closing_start = token.rfind('\n').expect("closing line starts a line") + 1;
    let indent = &token[closing_start..token.len() - 3];
    if body_start == closing_start {
        return Ok(String::new());
    }

    let mut out = String::new();
    let mut line_start = body_start;
    for (index, line) in token[body_start..closing_start - 1].split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let offset = span.start + line_start;
        line_start += line.len() + 1;
        if line.chars().all(|c| c == ' ' || c == '\t') {
            continue;
        }
        let Some(text) = line.strip_prefix(indent) else {
            let width = line.len() - line.trim_start_matches([' ', '\t']).len();
            return Err(Error::new(
                Code::Syntax,
                "line is indented less than the closing \"\"\"",
                Label::new(Span::new(span.file, offset, offset + width.max(1))),
            )
            .with_hint("start each line with the same spaces or tabs as the closing \"\"\""));
        };
        out.push_str(&unescape(text, span.file, offset + indent.len())?);
    }
    Ok(out)
}

/// The text of a `'…'` token, which has no escapes.
pub(super) fn raw(token: &str) -> &str {
    &token[1..token.len() - 1]
}

/// Reads the escapes in `text`, which starts at byte `offset` of `file`.
fn unescape(text: &str, file: FileId, offset: usize) -> Result<String, Error> {
    let bad = |start: usize, end: usize, message: String| {
        Error::new(
            Code::BadEscape,
            message,
            Label::new(Span::new(file, offset + start, offset + end)),
        )
    };

    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        if c != '\\' {
            out.push(c);
            at += c.len_utf8();
            continue;
        }
        let after = at + 1;
        match text[after..].chars().next() {
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let (len, result) = unicode(&text[after + 1..]);
                let end = after + 1 + len;
                out.push(result.map_err(|message| bad(at, end, message))?);
                at = end;
                continue;
            }
            Some(other) => {
                return Err(bad(
                    at,
                    after + other.len_utf8(),
                    format!("unknown escape \\{other}"),
                )
                .with_hint(ESCAPES));
            }
            None => {
                return Err(
                    bad(at, after, "escape has no character after it".into()).with_hint(ESCAPES)
                );
            }
        }
        at = after + 1;
    }
    Ok(out)
}

/// Reads the `{…}` after `\u`. Returns how many bytes it covers and the
/// character, or why it isn't one.
fn unicode(rest: &str) -> (usize, Result<char, String>) {
    let Some(inside) = rest.strip_prefix('{') else {
        return (0, Err(r"\u needs braces, like \u{1F98E}".into()));
    };
    let Some(close) = inside.find('}') else {
        return (1, Err(r"\u{ is not closed".into()));
    };
    let hex = &inside[..close];
    let len = close + 2;
    if hex.is_empty() || hex.len() > 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return (len, Err(r"\u{…} needs 1 to 6 hex digits".into()));
    }
    let code = u32::from_str_radix(hex, 16).expect("checked as 1 to 6 hex digits");
    if code == 0 {
        return (
            len,
            Err(r"\u{0} is not allowed, because C strings can't hold it".into()),
        );
    }
    match char::from_u32(code) {
        Some(c) => (len, Ok(c)),
        None => (len, Err(format!(r"\u{{{hex}}} is not a Unicode character"))),
    }
}
