//! Cutting clean text into tokens.
//!
//! The lexer only finds where each token starts and ends. It keeps comments
//! and newlines so tools can rebuild the file, and it leaves meaning to
//! later steps.

use alloc::format;
use alloc::vec::Vec;

use crate::error::{Code, Error, Label};
use crate::source::{FileId, Sources, Span};

/// What kind of text a token covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// A key, choice, boolean or directive name, such as `lock-screen`.
    Word,
    /// `//` up to the end of its line, without the newline.
    Comment,
    Newline,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Comma,
    Plus,
    Question,
    /// `::`, which starts a directive.
    Directive,
    /// `--`, which switches config off.
    Off,
}

/// A token and the text it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Cuts a file into tokens. Spaces and tabs only separate tokens, so they
/// are left out. The first problem stops the lexer.
pub fn tokenize(sources: &Sources, file: FileId) -> Result<Vec<Token>, Error> {
    Lexer {
        text: sources.text(file),
        file,
        at: 0,
        tokens: Vec::new(),
    }
    .run()
}

struct Lexer<'a> {
    text: &'a str,
    file: FileId,
    at: usize,
    tokens: Vec<Token>,
}

impl Lexer<'_> {
    fn run(mut self) -> Result<Vec<Token>, Error> {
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
                '-' if self.followed_by('-') => self.symbol(TokenKind::Off, 2),
                '/' if self.followed_by('/') => {
                    self.skip_while(|c| c != '\n');
                    self.push(TokenKind::Comment, start);
                }
                'a'..='z' | 'A'..='Z' => self.word()?,
                _ => return Err(self.unexpected(c)),
            }
        }
        Ok(self.tokens)
    }

    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    /// Whether the character after the current one is `c`.
    fn followed_by(&self, c: char) -> bool {
        let mut rest = self.text[self.at..].chars();
        rest.next();
        rest.next() == Some(c)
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
            .with_hint("keys are lowercase letters and digits joined by single hyphens, like lock-screen"));
        }
        self.push(TokenKind::Word, start);
        Ok(())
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
            _ => error,
        }
    }
}

/// Whether `word` is lowercase kebab-case: letters and digits in groups
/// joined by single hyphens, starting with a letter.
fn is_key(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_lowercase())
        && word.split('-').all(|group| {
            !group.is_empty()
                && group
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}
