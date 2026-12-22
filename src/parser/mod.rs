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
use syntax::{
    Comments, Directive, DirectiveKind, Document, Element, Entry, Item, Key, Label as EntryLabel, Node,
    NodeKind, Statement,
};

/// The Kugi language version this parser reads.
const VERSION: i64 = 1;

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
        let mut version: Option<Span> = None;
        let mut pending = Vec::new();
        while let Some(token) = self.peek() {
            match token.kind {
                TokenKind::Newline => {
                    if self.ends_blank_line() {
                        entries.extend(pending.drain(..).map(Entry::Comment));
                    }
                    self.at += 1;
                }
                TokenKind::Comment => {
                    pending.push(token.span);
                    self.at += 1;
                }
                _ => {
                    let before = core::mem::take(&mut pending);
                    let mut entry = if self.at_directive() {
                        Entry::Directive(self.directive()?)
                    } else {
                        Entry::Statement(self.statement()?)
                    };
                    let comments = Comments {
                        before,
                        after: self.trailing_comment(),
                    };
                    match &mut entry {
                        Entry::Statement(statement) => statement.comments = comments,
                        Entry::Directive(directive) => directive.comments = comments,
                        Entry::Comment(_) => unreachable!("comments are read above"),
                    }
                    check_version(&entry, &mut version)?;
                    entries.push(entry);
                    self.end_of_line()?;
                    self.skip_comment();
                }
            }
        }
        entries.extend(pending.into_iter().map(Entry::Comment));
        if version.is_none() {
            return Err(missing_version(Span::new(self.file, 0, 0)));
        }
        Ok(Document { entries })
    }

    /// Whether the next tokens are a directive, switched off or not.
    fn at_directive(&self) -> bool {
        let ahead = usize::from(self.peek().is_some_and(|token| token.kind == TokenKind::Off));
        self.peek_at(ahead)
            .is_some_and(|token| token.kind == TokenKind::Directive)
    }

    /// `::`, a directive name, then its arguments.
    fn directive(&mut self) -> Result<Directive, Error> {
        let off = self.off()?;
        let marker = self.bump();
        let name = match self.peek() {
            Some(token) if token.kind == TokenKind::Word => token,
            found => return Err(self.unexpected(found, "expected a directive name")),
        };
        if name.span.start == marker.span.end {
            return Err(syntax(name.span, String::from(":: needs a space after it")));
        }
        self.at += 1;
        let mut end = name.span;
        let kind = match self.text_of(name) {
            "version" => DirectiveKind::Version(self.integer_argument(name, &mut end)?),
            "schema" | "defines" => {
                let name_text = self.string_argument(name, &mut end)?;
                let version = self.integer_argument(name, &mut end)?;
                if self.text_of(name) == "schema" {
                    DirectiveKind::Schema { name: name_text, version }
                } else {
                    DirectiveKind::Defines { name: name_text, version }
                }
            }
            "include" => {
                let optional = self.peek().is_some_and(|token| {
                    token.kind == TokenKind::Question && token.span.start == name.span.end
                });
                if optional {
                    end = self.bump().span;
                } else if let Some(question) =
                    self.peek().filter(|token| token.kind == TokenKind::Question)
                {
                    return Err(syntax(question.span, String::from("? must touch include"))
                        .with_hint("write include? \"path\""));
                }
                let path = self.string_argument(name, &mut end)?;
                DirectiveKind::Include { path, optional }
            }
            other => {
                return Err(Error::new(
                    Code::UnknownDirective,
                    format!("unknown directive {other}"),
                    Label::new(name.span),
                )
                .with_hint("directives are version, schema, defines, include and include?"));
            }
        };
        if off.is_some() {
            self.check_off_ends_line()?;
        }
        Ok(Directive {
            comments: Comments::default(),
            off,
            kind,
            span: Span::new(self.file, marker.span.start, end.end),
        })
    }

    /// A quoted string argument after `end`, which it then moves past.
    fn string_argument(&mut self, name: Token, end: &mut Span) -> Result<String, Error> {
        let token = self.argument(name, *end)?;
        if token.kind != TokenKind::String {
            return Err(self.unexpected(Some(token), "expected a quoted string"));
        }
        *end = token.span;
        match value::read(self.sources, token)? {
            Value::String(text) => Ok(text),
            _ => unreachable!("string tokens read as strings"),
        }
    }

    /// An integer argument after `end`, which it then moves past.
    fn integer_argument(&mut self, name: Token, end: &mut Span) -> Result<i64, Error> {
        let token = self.argument(name, *end)?;
        if token.kind != TokenKind::Number {
            return Err(self.unexpected(Some(token), "expected a version number"));
        }
        *end = token.span;
        match value::read(self.sources, token)? {
            Value::Integer(number) => Ok(number),
            _ => Err(syntax(token.span, String::from("a version is a whole number, like 1"))),
        }
    }

    /// The next directive argument, which needs a space before it.
    fn argument(&mut self, name: Token, after: Span) -> Result<Token, Error> {
        match self.peek() {
            Some(token) if !matches!(token.kind, TokenKind::Newline | TokenKind::Comment) => {
                if token.span.start == after.end {
                    return Err(syntax(token.span, String::from("put a space before each argument")));
                }
                self.at += 1;
                Ok(token)
            }
            found => {
                let directive = self.text_of(name);
                Err(self.unexpected(found, &format!("{directive} needs another argument")))
            }
        }
    }

    /// A key, then an optional label and a value, or `+` and a list.
    fn statement(&mut self) -> Result<Statement, Error> {
        let off = self.off()?;
        let mut statement = self.live_statement()?;
        statement.off = off;
        if off.is_some() {
            self.check_off_ends_line()?;
        }
        Ok(statement)
    }

    fn live_statement(&mut self) -> Result<Statement, Error> {
        let token = self.expect_key()?;
        let key = Key {
            name: String::from(self.text_of(token)),
            span: token.span,
        };
        if let Some(plus) = self.append_sign() {
            self.check_space(&key, key.span, plus)?;
            let value = self.appended_list(&key, plus)?;
            return Ok(Statement {
                comments: Comments::default(),
                off: None,
                key,
                label: None,
                append: Some(plus.span),
                value,
            });
        }
        let label = self.label(&key)?;
        let before_value = label.as_ref().map_or(key.span, |label| label.span);
        let value = self.value_after(&key, before_value)?;
        Ok(Statement {
            comments: Comments::default(),
            off: None,
            key,
            label,
            append: None,
            value,
        })
    }

    fn expect_key(&mut self) -> Result<Token, Error> {
        match self.peek() {
            Some(token) if token.kind == TokenKind::Word => {
                self.at += 1;
                Ok(token)
            }
            Some(token) if token.kind == TokenKind::Directive => Err(syntax(
                token.span,
                String::from("directives go at the top level"),
            )),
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

    /// A `+` that appends. A `+` touching a number is a sign instead, which
    /// numbers can't have.
    fn append_sign(&self) -> Option<Token> {
        let plus = self.peek().filter(|token| token.kind == TokenKind::Plus)?;
        let signs_a_number = self.peek_at(1).is_some_and(|next| {
            next.kind == TokenKind::Number && next.span.start == plus.span.end
        });
        (!signs_a_number).then_some(plus)
    }

    /// The list after `+`. Anything else is `append-not-list`.
    fn appended_list(&mut self, key: &Key, plus: Token) -> Result<Node, Error> {
        self.at += 1;
        match self.peek() {
            Some(token) if token.kind == TokenKind::LeftBracket => self.list(),
            found => {
                let span = found.map_or(plus.span, |token| token.span);
                Err(Error::new(
                    Code::AppendNotList,
                    format!("{} + needs a list to add", key.name),
                    Label::new(span),
                )
                .with_hint(format!("write {} + [\"item\"]", key.name)))
            }
        }
    }

    /// The value after `before`, which ends the key or its label.
    fn value_after(&mut self, key: &Key, before: Span) -> Result<Node, Error> {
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
        self.value()
    }

    /// A value: one token, a block or a list.
    fn value(&mut self) -> Result<Node, Error> {
        let found = self.peek();
        match found.map(|token| token.kind) {
            Some(TokenKind::LeftBrace) => self.block(),
            Some(TokenKind::LeftBracket) => self.list(),
            Some(kind) if starts_value(kind) => {
                let token = self.bump();
                Ok(Node {
                    kind: NodeKind::Scalar(value::read(self.sources, token)?),
                    span: token.span,
                })
            }
            Some(TokenKind::Plus) if self.append_sign().is_none() => {
                Err(syntax(self.tokens[self.at].span, String::from("numbers have no leading +"))
                    .with_hint("write 5, not +5"))
            }
            _ => Err(self.unexpected(found, "expected a value")),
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
        let mut entries = Vec::new();
        let span = self.container(TokenKind::RightBrace, "block", |parser, part| {
            match part {
                Part::Comment(span) => entries.push(Entry::Comment(span)),
                Part::Entry(before) => {
                    let mut statement = parser.statement()?;
                    statement.comments = Comments {
                        before,
                        after: parser.trailing_comment(),
                    };
                    entries.push(Entry::Statement(statement));
                }
            }
            Ok(())
        })?;
        Ok(Node {
            kind: NodeKind::Block(entries),
            span,
        })
    }

    /// `[`, then values separated by commas or new lines, then `]`. One
    /// trailing comma is allowed.
    fn list(&mut self) -> Result<Node, Error> {
        let mut elements = Vec::new();
        let span = self.container(TokenKind::RightBracket, "list", |parser, part| {
            match part {
                Part::Comment(span) => elements.push(Element::Comment(span)),
                Part::Entry(before) => {
                    let off = parser.off()?;
                    let value = parser.value()?;
                    if off.is_some() {
                        parser.check_off_ends_line()?;
                    }
                    elements.push(Element::Item(Item {
                        comments: Comments {
                            before,
                            after: parser.trailing_comment(),
                        },
                        off,
                        value,
                    }));
                }
            }
            Ok(())
        })?;
        Ok(Node {
            kind: NodeKind::List(elements),
            span,
        })
    }

    /// Reads a bracketed container up to `close`, passing each comment
    /// that stands alone and each entry, with the comments above it, to
    /// `part`. Returns the span from opening to closing bracket.
    fn container(
        &mut self,
        close: TokenKind,
        what: &str,
        mut part: impl FnMut(&mut Self, Part) -> Result<(), Error>,
    ) -> Result<Span, Error> {
        let open = self.bump();
        let closer = if close == TokenKind::RightBrace { "}" } else { "]" };
        let not_closed = || {
            syntax(open.span, format!("{what} is not closed")).with_hint(format!("close it with {closer}"))
        };
        let mut pending = Vec::new();
        loop {
            let Some(token) = self.peek() else {
                return Err(not_closed());
            };
            match token.kind {
                TokenKind::Newline => {
                    if self.ends_blank_line() {
                        for comment in pending.drain(..) {
                            part(self, Part::Comment(comment))?;
                        }
                    }
                    self.at += 1;
                }
                TokenKind::Comment => {
                    pending.push(token.span);
                    self.at += 1;
                }
                kind if kind == close => {
                    for comment in pending.drain(..) {
                        part(self, Part::Comment(comment))?;
                    }
                    self.at += 1;
                    return Ok(Span::new(self.file, open.span.start, token.span.end));
                }
                _ => {
                    part(self, Part::Entry(core::mem::take(&mut pending)))?;
                    match self.peek() {
                        Some(token) if token.kind == TokenKind::Comma => {
                            self.at += 1;
                            self.skip_comment();
                        }
                        Some(token) if token.kind == TokenKind::Comment => self.at += 1,
                        Some(token) if token.kind == TokenKind::Newline || token.kind == close => {}
                        None => return Err(not_closed()),
                        found => {
                            return Err(self.unexpected(found, "expected a comma or the end of the line"));
                        }
                    }
                }
            }
        }
    }

    /// Whether the new line at the current token ends a line with nothing
    /// on it.
    fn ends_blank_line(&self) -> bool {
        self.at == 0 || self.tokens[self.at - 1].kind == TokenKind::Newline
    }

    /// The comment at the end of the entry just read, after one comma.
    fn trailing_comment(&self) -> Option<Span> {
        let ahead = usize::from(self.peek().is_some_and(|token| token.kind == TokenKind::Comma));
        self.peek_at(ahead)
            .filter(|token| token.kind == TokenKind::Comment)
            .map(|token| token.span)
    }

    fn skip_comment(&mut self) {
        if self.peek().is_some_and(|token| token.kind == TokenKind::Comment) {
            self.at += 1;
        }
    }

    /// A `--` mark, which must start its line and have a space after it.
    fn off(&mut self) -> Result<Option<Span>, Error> {
        let Some(mark) = self.peek().filter(|token| token.kind == TokenKind::Off) else {
            return Ok(None);
        };
        let starts_line = self.at == 0 || self.tokens[self.at - 1].kind == TokenKind::Newline;
        if !starts_line {
            return Err(syntax(mark.span, String::from("-- must start its line"))
                .with_hint("put what you switch off on a line of its own"));
        }
        if self.peek_at(1).is_some_and(|next| next.span.start == mark.span.end) {
            return Err(syntax(mark.span, String::from("-- needs a space after it")));
        }
        self.at += 1;
        Ok(Some(mark.span))
    }

    /// What `--` switches off must end its line. One comma or comment may
    /// follow it.
    fn check_off_ends_line(&self) -> Result<(), Error> {
        let mut ahead = 0;
        if self.peek().is_some_and(|token| token.kind == TokenKind::Comma) {
            ahead = 1;
        }
        match self.peek_at(ahead) {
            None => Ok(()),
            Some(token) if matches!(token.kind, TokenKind::Newline | TokenKind::Comment) => Ok(()),
            Some(token) => Err(syntax(token.span, String::from("switched-off config must end its line"))
                .with_hint("move what follows to the next line")),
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

/// One part of a bracketed container.
enum Part {
    /// A comment that stands alone.
    Comment(Span),
    /// The start of an entry, with the comments directly above it.
    Entry(Vec<Span>),
}

/// Checks the version rules as each top-level entry arrives: the version
/// line comes first, once, switched on, and names a supported version.
fn check_version(entry: &Entry, version: &mut Option<Span>) -> Result<(), Error> {
    let bad = |span: Span, message: String| Error::new(Code::BadVersion, message, Label::new(span));
    let (directive, number) = match entry {
        Entry::Directive(directive @ Directive { kind: DirectiveKind::Version(number), .. }) => {
            (directive, *number)
        }
        Entry::Statement(Statement { key, .. }) if version.is_none() => {
            return Err(missing_version(key.span));
        }
        Entry::Directive(directive) if version.is_none() => {
            return Err(missing_version(directive.span));
        }
        _ => return Ok(()),
    };
    if let Some(first) = *version {
        return Err(bad(directive.span, String::from("the version is set twice"))
            .with_related(Label::new(first).with_text("first set here")));
    }
    if let Some(off) = directive.off {
        return Err(bad(off, String::from("the version line can't be switched off")));
    }
    if number != VERSION {
        return Err(bad(directive.span, format!("Kugi version {number} is not supported"))
            .with_hint(format!("this implementation reads version {VERSION}")));
    }
    *version = Some(directive.span);
    Ok(())
}

fn missing_version(span: Span) -> Error {
    Error::new(
        Code::BadVersion,
        String::from("the file must start with :: version 1"),
        Label::new(span),
    )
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
