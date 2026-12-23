//! Cutting clean text into tokens.
//!
//! The lexer only finds where each token starts and ends. It keeps comments
//! and newlines so tools can rebuild the file, and it leaves meaning to
//! later steps.

use alloc::format;
use alloc::vec::Vec;

use crate::error::{Code, Error, Label};
use crate::source::{FileId, Sources, Span};

const TRIPLE_QUOTE: &str = "\"\"\"";

/// What kind of text a token covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// A key, choice, boolean or directive name, such as `lock-screen`.
    Word,
    /// Text that starts like a number, such as `42`, `-0.25`, `1h30m`,
    /// `512KiB`, `80%` or `0xff`. The values step decides what it means.
    Number,
    /// `#` and the letters and digits after it, such as `#88c0d0`.
    Color,
    /// `"text"`, quotes included. Escapes are left as written.
    String,
    /// `'text'`, quotes included.
    RawString,
    /// From the opening `"""` to the closing one, both included.
    MultilineString,
    /// `//` up to the end of its line, without the newline.
    Comment,
    /// The end of a line.
    Newline,
    /// `{`
    LeftBrace,
    /// `}`
    RightBrace,
    /// `[`
    LeftBracket,
    /// `]`
    RightBracket,
    /// `,`
    Comma,
    /// `+`
    Plus,
    /// `?`, as in `include?`.
    Question,
    /// `::`, which starts a directive.
    Directive,
    /// `!`, which switches config off.
    Off,
}

/// A token and the text it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    /// What kind of token it is.
    pub kind: TokenKind,
    /// The text the token covers.
    pub span: Span,
}

/// Cuts a file into tokens. Spaces and tabs only separate tokens, so they
/// are left out. The first problem stops the lexer.
pub fn tokenize(sources: &Sources, file: FileId) -> Result<Vec<Token>, Error> {
    match tokenize_until_error(sources, file) {
        (tokens, None) => Ok(tokens),
        (_, Some(error)) => Err(error),
    }
}

/// The tokens before the first problem, and the problem if there is one.
/// The parser reads these so a problem it meets earlier in the file is
/// reported first.
pub(crate) fn tokenize_until_error(sources: &Sources, file: FileId) -> (Vec<Token>, Option<Error>) {
    let mut lexer = Lexer {
        text: sources.text(file),
        file,
        at: 0,
        tokens: Vec::new(),
    };
    let error = lexer.run().err();
    (lexer.tokens, error)
}

struct Lexer<'a> {
    text: &'a str,
    file: FileId,
    at: usize,
    tokens: Vec<Token>,
}

impl Lexer<'_> {
    fn run(&mut self) -> Result<(), Error> {
        while let Some(c) = self.peek() {
            let start = self.at;
            match c {
                ' ' | '\t' => self.at += 1,
                '\n' => self.symbol(TokenKind::Newline, 1),
                '{' => self.symbol(TokenKind::LeftBrace, 1),
                '}' => self.symbol(TokenKind::RightBrace, 1),
                '[' => self.symbol(TokenKind::LeftBracket, 1),
                ']' => self.symbol(TokenKind::RightBracket, 1),
                ',' => self.symbol(TokenKind::Comma, 1),
                '+' => self.symbol(TokenKind::Plus, 1),
                '?' => self.symbol(TokenKind::Question, 1),
                ':' if self.followed_by(':') => self.symbol(TokenKind::Directive, 2),
                '!' => self.symbol(TokenKind::Off, 1),
                '-' if self.followed_by_digit() => {
                    self.at += 1;
                    self.number(start);
                }
                '0'..='9' => self.number(start),
                '#' => self.color()?,
                '/' if self.followed_by('/') => {
                    self.skip_while(|c| c != '\n');
                    self.push(TokenKind::Comment, start);
                }
                '"' if self.text[self.at..].starts_with(TRIPLE_QUOTE) => self.multiline()?,
                '"' => self.quoted('"', TokenKind::String)?,
                '\'' => self.quoted('\'', TokenKind::RawString)?,
                'a'..='z' | 'A'..='Z' => self.word()?,
                _ => return Err(self.unexpected(c)),
            }
        }
        Ok(())
    }

    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    /// The character after the current one.
    fn peek_second(&self) -> Option<char> {
        self.text[self.at..].chars().nth(1)
    }

    fn followed_by(&self, c: char) -> bool {
        self.peek_second() == Some(c)
    }

    fn followed_by_digit(&self) -> bool {
        self.peek_second().is_some_and(|c| c.is_ascii_digit())
    }

    fn skip_while(&mut self, keep: impl Fn(char) -> bool) {
        while let Some(c) = self.peek().filter(|&c| keep(c)) {
            self.at += c.len_utf8();
        }
    }

    fn push(&mut self, kind: TokenKind, start: usize) {
        self.tokens.push(Token {
            kind,
            span: Span::new(self.file, start, self.at),
        });
    }

    fn symbol(&mut self, kind: TokenKind, len: usize) {
        let start = self.at;
        self.at += len;
        self.push(kind, start);
    }

    /// Number-like text. Everything that could belong to a number, unit or
    /// percent is taken, so `5M` or `1.2.3` reach the values step whole and
    /// get one clear error there.
    fn number(&mut self, start: usize) {
        self.skip_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '%'));
        self.push(TokenKind::Number, start);
    }

    fn color(&mut self) -> Result<(), Error> {
        let start = self.at;
        if !self
            .peek_second()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        {
            return Err(self.unexpected('#'));
        }
        self.at += 1;
        self.skip_while(|c| c.is_ascii_alphanumeric());
        self.push(TokenKind::Color, start);
        Ok(())
    }

    /// A key-like word. The whole run of word characters is taken first, so
    /// an error names `lock_screen` and not just `lock`.
    fn word(&mut self) -> Result<(), Error> {
        let start = self.at;
        self.skip_while(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        let word = &self.text[start..self.at];
        if !is_key(word) {
            return Err(Error::new(
                Code::Syntax,
                format!("{word} is not a valid key"),
                Label::new(Span::new(self.file, start, self.at)),
            )
            .with_hint(
                "keys are lowercase letters and digits joined by single hyphens, like lock-screen",
            ));
        }
        self.push(TokenKind::Word, start);
        Ok(())
    }

    /// A string on one line. In a `"` string a backslash keeps the next
    /// character from closing it; the values step checks the escape.
    fn quoted(&mut self, quote: char, kind: TokenKind) -> Result<(), Error> {
        let start = self.at;
        self.at += 1;
        loop {
            match self.peek() {
                Some(c) if c == quote => break,
                None | Some('\n') => return Err(self.unclosed(start)),
                Some('\\') if quote == '"' => {
                    self.at += 1;
                    match self.peek() {
                        None | Some('\n') => return Err(self.unclosed(start)),
                        Some(c) => self.string_char(c)?,
                    }
                }
                Some(c) => self.string_char(c)?,
            }
        }
        self.at += 1;
        self.push(kind, start);
        Ok(())
    }

    /// A `"""` string. Its text starts on the next line, and it ends at the
    /// first line that starts with `"""` after any indentation.
    fn multiline(&mut self) -> Result<(), Error> {
        let start = self.at;
        self.at += TRIPLE_QUOTE.len();
        self.skip_while(|c| c == ' ' || c == '\t');
        if self.peek().is_some_and(|c| c != '\n') {
            return Err(Error::new(
                Code::Syntax,
                "multi-line string text must start on the next line",
                Label::new(Span::new(self.file, start, start + TRIPLE_QUOTE.len())),
            ));
        }
        while self.peek() == Some('\n') {
            self.at += 1;
            self.skip_while(|c| c == ' ' || c == '\t');
            if self.text[self.at..].starts_with(TRIPLE_QUOTE) {
                self.at += TRIPLE_QUOTE.len();
                self.push(TokenKind::MultilineString, start);
                return Ok(());
            }
            while let Some(c) = self.peek().filter(|&c| c != '\n') {
                self.string_char(c)?;
            }
        }
        Err(Error::new(
            Code::Syntax,
            "multi-line string is not closed",
            Label::new(Span::new(self.file, start, start + TRIPLE_QUOTE.len())),
        )
        .with_hint("close it with \"\"\" on a line of its own"))
    }

    /// Takes one character of string text. Control characters other than
    /// tab can't be written directly.
    fn string_char(&mut self, c: char) -> Result<(), Error> {
        if c.is_control() && c != '\t' {
            return Err(Error::new(
                Code::Syntax,
                format!("control character {} in a string", c.escape_debug()),
                Label::new(Span::new(self.file, self.at, self.at + c.len_utf8())),
            ));
        }
        self.at += c.len_utf8();
        Ok(())
    }

    fn unclosed(&self, start: usize) -> Error {
        Error::new(
            Code::Syntax,
            "string is not closed",
            Label::new(Span::new(self.file, start, start + 1)),
        )
        .with_hint("close it on the same line, or use \"\"\" for text over several lines")
    }

    fn unexpected(&self, c: char) -> Error {
        let span = Span::new(self.file, self.at, self.at + c.len_utf8());
        let error = Error::new(
            Code::Syntax,
            format!("unexpected character {}", c.escape_debug()),
            Label::new(span),
        );
        match c {
            '=' | ':' => error.with_hint("write the value after its key, like timeout 5m"),
            '#' => error.with_hint("comments start with //"),
            '-' if self.followed_by('-') => {
                error.with_hint("comments start with //, and ! switches config off")
            }
            _ => error,
        }
    }
}

/// Whether `word` is lowercase kebab-case: letters and digits in groups
/// joined by single hyphens, starting with a letter.
pub(crate) fn is_key(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_lowercase())
        && word.split('-').all(|group| {
            !group.is_empty()
                && group
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}
