//! Turning tokens into a syntax tree.
//!
//! The parser reads one file's tokens in order. It stops at the first
//! error, and keeps comments so tools can print the file back.

pub mod syntax;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::error::{Code, Error, Label};
use crate::lexer::{Token, TokenKind, tokenize};
use crate::source::{FileId, Sources, Span};
use crate::value;
use crate::value::Value;
use syntax::{Document, Entry, Key, Label as EntryLabel, Node, NodeKind, Statement};

/// Parses one file into its syntax tree.
pub fn parse(sources: &Sources, file: FileId) -> Result<Document, Error> {
    Parser {
        sources,
        file,
        text: sources.text(file),
        tokens: tokenize(sources, file)?,
        at: 0,
    }
    .document()
}

struct Parser<'a> {
    sources: &'a Sources,
    file: FileId,
    text: &'a str,
    tokens: Vec<Token>,
    at: usize,
}

impl Parser<'_> {
    fn document(mut self) -> Result<Document, Error> {
        let mut entries = Vec::new();
        while let Some(token) = self.peek() {
            match token.kind {
                TokenKind::Newline => self.at += 1,
                TokenKind::Comment => {
                    entries.push(Entry::Comment(token.span));
                    self.at += 1;
                }
                _ => {
                    entries.push(Entry::Statement(self.statement()?));
                    self.end_of_line()?;
                }
            }
        }
        Ok(Document { entries })
    }

    /// A key, an optional label, then a value.
    fn statement(&mut self) -> Result<Statement, Error> {
        let token = self.expect_key()?;
        let key = Key {
            name: String::from(self.text_of(token)),
            span: token.span,
        };
        let label = self.label(&key)?;
        let before_value = label.as_ref().map_or(key.span, |label| label.span);
        let value = self.value(&key, before_value)?;
        Ok(Statement { key, label, value })
    }

    fn expect_key(&mut self) -> Result<Token, Error> {
        match self.peek() {
            Some(token) if token.kind == TokenKind::Word => {
                self.at += 1;
                Ok(token)
            }
            found => Err(self.unexpected(found, "expected a key")),
        }
    }

    /// A quoted string after a key is a label when a value follows it on
    /// the same line. Otherwise it is the value itself.
    fn label(&mut self, key: &Key) -> Result<Option<EntryLabel>, Error> {
        let Some(token) = self.peek() else {
            return Ok(None);
        };
        let quoted = matches!(token.kind, TokenKind::String | TokenKind::RawString);
        let value_follows = self.peek_at(1).is_some_and(|next| starts_value(next.kind));
        if !quoted || !value_follows {
            return Ok(None);
        }
        self.check_space(key, key.span, token)?;
        self.at += 1;
        let Value::String(text) = value::read(self.sources, token)? else {
            unreachable!("string tokens read as strings");
        };
        Ok(Some(EntryLabel {
            text,
            span: token.span,
        }))
    }

    /// The value after `before`, which ends the key or its label.
    fn value(&mut self, key: &Key, before: Span) -> Result<Node, Error> {
        let Some(token) = self.peek() else {
            return Err(self.missing_value(key));
        };
        let ends_statement = matches!(
            token.kind,
            TokenKind::Newline
                | TokenKind::Comment
                | TokenKind::Comma
                | TokenKind::RightBrace
                | TokenKind::RightBracket
        );
        if ends_statement {
            return Err(self.missing_value(key));
        }
        self.check_space(key, before, token)?;
        match token.kind {
            TokenKind::LeftBrace => self.block(),
            kind if starts_value(kind) => {
                self.at += 1;
                Ok(Node {
                    kind: NodeKind::Scalar(value::read(self.sources, token)?),
                    span: token.span,
                })
            }
            TokenKind::Plus if self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Number) => {
                Err(syntax(token.span, String::from("numbers have no leading +"))
                    .with_hint("write 5, not +5"))
            }
            _ => Err(self.unexpected(Some(token), "expected a value")),
        }
    }

    /// A key and what follows it need a space between them, unless what
    /// follows starts with punctuation.
    fn check_space(&self, key: &Key, before: Span, token: Token) -> Result<(), Error> {
        let punctuation = matches!(
            token.kind,
            TokenKind::LeftBrace | TokenKind::LeftBracket | TokenKind::Plus
        );
        if token.span.start == before.end && !punctuation {
            return Err(syntax(
                Span::new(self.file, before.start, token.span.end),
                format!("{} needs a space before its value", key.name),
            ));
        }
        Ok(())
    }

    /// `{`, then statements separated by commas or new lines, then `}`.
    /// One trailing comma is allowed.
    fn block(&mut self) -> Result<Node, Error> {
        let open = self.bump();
        let mut entries = Vec::new();
        loop {
            let Some(token) = self.peek() else {
                return Err(syntax(open.span, String::from("block is not closed"))
                    .with_hint("close it with }"));
            };
            match token.kind {
                TokenKind::Newline => self.at += 1,
                TokenKind::Comment => {
                    entries.push(Entry::Comment(token.span));
                    self.at += 1;
                }
                TokenKind::RightBrace => {
                    self.at += 1;
                    return Ok(Node {
                        kind: NodeKind::Block(entries),
                        span: Span::new(self.file, open.span.start, token.span.end),
                    });
                }
                _ => {
                    entries.push(Entry::Statement(self.statement()?));
                    self.after_entry(open)?;
                }
            }
        }
    }

    /// After an entry in a block: a comma, the end of the line, or the
    /// closing bracket.
    fn after_entry(&mut self, open: Token) -> Result<(), Error> {
        match self.peek() {
            Some(token) if token.kind == TokenKind::Comma => {
                self.at += 1;
                Ok(())
            }
            Some(token)
                if matches!(
                    token.kind,
                    TokenKind::Newline | TokenKind::Comment | TokenKind::RightBrace
                ) =>
            {
                Ok(())
            }
            None => Err(syntax(open.span, String::from("block is not closed"))
                .with_hint("close it with }")),
            found => Err(self.unexpected(found, "expected a comma or the end of the line")),
        }
    }

    /// After a top-level statement: a comment, then the end of the line.
    fn end_of_line(&mut self) -> Result<(), Error> {
        match self.peek() {
            None => Ok(()),
            Some(token) if matches!(token.kind, TokenKind::Newline | TokenKind::Comment) => Ok(()),
            Some(token) if token.kind == TokenKind::Comma => Err(syntax(
                token.span,
                String::from("top-level statements go on their own lines"),
            )
            .with_hint("start a new line instead of using a comma")),
            found => Err(self.unexpected(found, "expected the end of the line")),
        }
    }

    fn bump(&mut self) -> Token {
        let token = self.tokens[self.at];
        self.at += 1;
        token
    }

    fn peek(&self) -> Option<Token> {
        self.peek_at(0)
    }

    fn peek_at(&self, ahead: usize) -> Option<Token> {
        self.tokens.get(self.at + ahead).copied()
    }

    fn text_of(&self, token: Token) -> &str {
        &self.text[token.span.start..token.span.end]
    }

    fn missing_value(&self, key: &Key) -> Error {
        syntax(key.span, format!("{} has no value", key.name))
    }

    /// An error for finding `found` where something else was expected.
    fn unexpected(&self, found: Option<Token>, expected: &str) -> Error {
        let (span, found) = match found {
            Some(token) => (token.span, self.describe(token)),
            None => {
                let end = self.text.len();
                (Span::new(self.file, end, end), String::from("the end of the file"))
            }
        };
        syntax(span, format!("{expected}, found {found}"))
    }

    /// How a token is named in messages.
    fn describe(&self, token: Token) -> String {
        match token.kind {
            TokenKind::Newline => String::from("the end of the line"),
            TokenKind::Comment => String::from("a comment"),
            TokenKind::String | TokenKind::RawString | TokenKind::MultilineString => {
                String::from("a string")
            }
            _ => String::from(self.text_of(token)),
        }
    }
}

/// Whether a token of this kind can start a value.
fn starts_value(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Word
            | TokenKind::Number
            | TokenKind::Color
            | TokenKind::String
            | TokenKind::RawString
            | TokenKind::MultilineString
            | TokenKind::LeftBrace
            | TokenKind::LeftBracket
    )
}

fn syntax(span: Span, message: String) -> Error {
    Error::new(Code::Syntax, message, Label::new(span))
}
