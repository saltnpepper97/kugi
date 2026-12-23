//! Turning tokens into a syntax tree.
//!
//! The parser reads one file's tokens in order. It stops at the first
//! error, and keeps comments so tools can print the file back.

pub(crate) mod check;
pub mod syntax;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::error::{Code, Error, Label};
use core::cell::Cell;

use crate::lexer::{Token, TokenKind, tokenize_until_error};
use crate::limits::Limits;
use crate::repeat::{Repeatable, path_of};
use crate::source::{FileId, Sources, Span};
use crate::value;
use crate::value::Value;
use check::{ItemTypes, Keys, Place, Type};
use syntax::{
    Comments, Directive, DirectiveKind, Document, Element, Entry, Item, Key, Label as EntryLabel,
    Node, NodeKind, Statement,
};

/// The Kugi language version this parser reads.
const VERSION: i64 = 1;

/// A parsed file and the warnings found in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    /// The file's syntax tree.
    pub document: Document,
    /// Problems that don't stop loading: inside switched-off config, or
    /// keys guessed to be repeatable.
    pub warnings: Vec<Error>,
    /// The paths of keys written more than once and so guessed to be
    /// repeatable, when [`Repeatable::guess`] is on.
    pub guessed: Vec<String>,
}

/// Parses one file into its syntax tree. The first error, in file order,
/// stops the parse. Keys in `repeatable` may be written more than once
/// in a block.
pub fn parse(
    sources: &Sources,
    file: FileId,
    limits: &Limits,
    repeatable: &Repeatable,
) -> Result<Parsed, Error> {
    let (tokens, lex_error) = tokenize_until_error(sources, file);
    let mut parser = Parser {
        sources,
        limits,
        depth: 0,
        file,
        text: sources.text(file),
        tokens,
        ran_out: Cell::new(false),
        at: 0,
        inside_off: false,
        warnings: Vec::new(),
        repeatable,
        path: String::new(),
        guessed: Vec::new(),
    };
    let result = parser.document();
    // Tokens stop at a lexer error. Reaching that point means the lexer's
    // problem is the next one in the file, so it is the one reported.
    if let Some(error) = lex_error.filter(|_| parser.ran_out.get()) {
        return Err(error);
    }
    let document = result?;
    Ok(Parsed {
        document,
        warnings: parser.warnings,
        guessed: parser.guessed,
    })
}

struct Parser<'a> {
    sources: &'a Sources,
    limits: &'a Limits,
    /// How many blocks and lists the parser is inside.
    depth: usize,
    file: FileId,
    text: &'a str,
    tokens: Vec<Token>,
    /// Whether the parser looked past the last token.
    ran_out: Cell<bool>,
    at: usize,
    /// Whether the parser is inside a switched-off block or list.
    inside_off: bool,
    warnings: Vec<Error>,
    repeatable: &'a Repeatable,
    /// The keys of the blocks the parser is inside, joined by dots.
    path: String,
    /// Keys guessed to be repeatable, by path.
    guessed: Vec<String>,
}

impl Parser<'_> {
    fn document(&mut self) -> Result<Document, Error> {
        let mut entries = Vec::new();
        let mut version: Option<Span> = None;
        let mut keys = Keys::default();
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
                    self.check_version_start(version)?;
                    let before = core::mem::take(&mut pending);
                    let mut entry = if self.at_directive() {
                        Entry::Directive(self.directive()?)
                    } else {
                        Entry::Statement(self.statement(&mut keys)?)
                    };
                    let comments = Comments {
                        before,
                        after: self.trailing_comment(),
                    };
                    match &mut entry {
                        Entry::Statement(statement) => statement.comments = comments,
                        Entry::Directive(directive) => {
                            directive.comments = comments;
                            if let DirectiveKind::Version(number) = directive.kind {
                                check_version_number(directive.span, number)?;
                                version = Some(directive.span);
                            }
                        }
                        Entry::Comment(_) => unreachable!("comments are read above"),
                    }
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

    /// Checks the version rules a top-level entry breaks before it is
    /// read, so they come out in file order: the version line comes first
    /// and once, and is never switched off.
    fn check_version_start(&self, version: Option<Span>) -> Result<(), Error> {
        let start = self.tokens[self.at].span;
        let off = self.peek().filter(|token| token.kind == TokenKind::Off);
        let is_version = self.at_directive()
            && self
                .peek_at(usize::from(off.is_some()) + 1)
                .is_some_and(|name| self.text_of(name) == "version");
        if !is_version {
            return match version {
                Some(_) => Ok(()),
                None => Err(missing_version(start)),
            };
        }
        let bad = |span, message: &str| {
            Error::new(Code::BadVersion, String::from(message), Label::new(span))
        };
        if let Some(first) = version {
            return Err(bad(start, "the version is set twice")
                .with_related(Label::new(first).with_text("first set here")));
        }
        if let Some(off) = off {
            return Err(bad(off.span, "the version line can't be switched off"));
        }
        Ok(())
    }

    /// Whether the next tokens are a directive, switched off or not.
    fn at_directive(&self) -> bool {
        let ahead = usize::from(
            self.peek()
                .is_some_and(|token| token.kind == TokenKind::Off),
        );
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
                    DirectiveKind::Schema {
                        name: name_text,
                        version,
                    }
                } else {
                    DirectiveKind::Defines {
                        name: name_text,
                        version,
                    }
                }
            }
            "include" => {
                let optional = self.peek().is_some_and(|token| {
                    token.kind == TokenKind::Question && token.span.start == name.span.end
                });
                if optional {
                    end = self.bump().span;
                } else if let Some(question) = self
                    .peek()
                    .filter(|token| token.kind == TokenKind::Question)
                {
                    return Err(syntax(question.span, String::from("? must touch include"))
                        .with_hint("write include? \"path\""));
                }
                let path = self.string_argument(name, &mut end)?;
                DirectiveKind::Include {
                    path,
                    path_span: end,
                    optional,
                }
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
            _ => Err(syntax(
                token.span,
                String::from("a version is a whole number, like 1"),
            )),
        }
    }

    /// The next directive argument, which needs a space before it.
    fn argument(&mut self, name: Token, after: Span) -> Result<Token, Error> {
        match self.peek() {
            Some(token) if !matches!(token.kind, TokenKind::Newline | TokenKind::Comment) => {
                if token.span.start == after.end {
                    return Err(syntax(
                        token.span,
                        String::from("put a space before each argument"),
                    ));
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

    /// A key, then an optional label and a value. The key and label are
    /// checked against `keys` before the value is read.
    fn statement(&mut self, keys: &mut Keys) -> Result<Statement, Error> {
        let off = self.off()?;
        let place = Place {
            off: off.is_some(),
            inside_off: self.inside_off,
        };
        let token = self.expect_key()?;
        let key = Key {
            name: String::from(self.text_of(token)),
            span: token.span,
        };
        let path = path_of(&self.path, &key.name);
        let repeatable = self.repeatable.contains(&path);
        if let Some(plus) = self.plus_sign() {
            return Err(self.no_plus(plus, repeatable));
        }

        let label = self.label(&key)?;
        let mut guessed = None;
        if repeatable {
            if let Some(label) = &label {
                let error = not_plain(&key, label.span, "can't be labeled");
                place.report(error, &mut self.warnings)?;
            }
        } else {
            let label_ref = label
                .as_ref()
                .map(|label| (label.text.as_str(), label.span));
            guessed = keys.check(
                &key.name,
                key.span,
                label_ref,
                place,
                self.repeatable.guess,
                &mut self.warnings,
            )?;
        }

        let value = self.switched(off.is_some(), |parser| {
            parser.within(&path, |parser| {
                let before_value = label.as_ref().map_or(key.span, |label| label.span);
                parser.value_after(&key, before_value)
            })
        })?;
        let block = matches!(value.kind, NodeKind::Block(_));
        if repeatable && block {
            let error = not_plain(&key, key.span, "can't hold a block");
            place.report(error, &mut self.warnings)?;
        }
        // A repeated key is guessed repeatable only if it could be one.
        if let Some(duplicate) = guessed {
            if block {
                return Err(duplicate);
            }
            self.warnings.push(
                duplicate
                    .with_hint("it reads as a list if the app lets this key repeat")
                    .as_warning(),
            );
            if !self.guessed.contains(&path) {
                self.guessed.push(path);
            }
        }
        if off.is_some() {
            self.check_off_ends_line()?;
        }
        Ok(Statement {
            comments: Comments::default(),
            off,
            key,
            label,
            value,
        })
    }

    /// Runs `read` inside the block of the key at `path`.
    fn within<T>(&mut self, path: &str, read: impl FnOnce(&mut Self) -> T) -> T {
        let outer = core::mem::replace(&mut self.path, String::from(path));
        let result = read(self);
        self.path = outer;
        result
    }

    /// Kugi has no `+`: a repeatable key is written again instead.
    fn no_plus(&self, plus: Token, repeatable: bool) -> Error {
        let hint = if repeatable {
            "repeat the key instead"
        } else if self.repeatable.guess {
            "repeat the key instead, if the app lets it repeat"
        } else {
            "this list can't be added to"
        };
        syntax(
            plus.span,
            String::from("Kugi has no + for adding to a list"),
        )
        .with_hint(hint)
    }

    /// Runs `read` inside switched-off config when `off` is set.
    fn switched<T>(&mut self, off: bool, read: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.inside_off;
        self.inside_off = outer || off;
        let result = read(self);
        self.inside_off = outer;
        result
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

    /// A `+` after a key. A `+` touching a number is a sign instead, which
    /// numbers can't have.
    fn plus_sign(&self) -> Option<Token> {
        let plus = self.peek().filter(|token| token.kind == TokenKind::Plus)?;
        let signs_a_number = self
            .peek_at(1)
            .is_some_and(|next| next.kind == TokenKind::Number && next.span.start == plus.span.end);
        (!signs_a_number).then_some(plus)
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
            Some(TokenKind::Plus) if self.plus_sign().is_none() => Err(syntax(
                self.tokens[self.at].span,
                String::from("numbers have no leading +"),
            )
            .with_hint("write 5, not +5")),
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
        let mut keys = Keys::default();
        let span = self.container(TokenKind::RightBrace, "block", |parser, part| {
            match part {
                Part::Comment(span) => entries.push(Entry::Comment(span)),
                Part::Entry(before) => {
                    let mut statement = parser.statement(&mut keys)?;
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
        let mut types = ItemTypes::default();
        let span = self.container(TokenKind::RightBracket, "list", |parser, part| {
            match part {
                Part::Comment(span) => elements.push(Element::Comment(span)),
                Part::Entry(before) => {
                    let off = parser.off()?;
                    let place = Place {
                        off: off.is_some(),
                        inside_off: parser.inside_off,
                    };
                    let value = parser.item(&mut types, place)?;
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

    /// A list item. Its type is checked as soon as it is known, before a
    /// nested block or list is read.
    fn item(&mut self, types: &mut ItemTypes, place: Place) -> Result<Node, Error> {
        let start = self.peek();
        let container = match start.map(|token| token.kind) {
            Some(TokenKind::LeftBrace) => Some(Type::Block),
            Some(TokenKind::LeftBracket) => Some(Type::List),
            _ => None,
        };
        if let (Some(kind), Some(start)) = (container, start) {
            types.check(kind, start.span, place, &mut self.warnings)?;
            return self.switched(place.off, Self::value);
        }
        let value = self.value()?;
        if let NodeKind::Scalar(scalar) = &value.kind {
            types.check(Type::of(scalar), value.span, place, &mut self.warnings)?;
        }
        Ok(value)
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
        if self.depth == self.limits.nesting {
            let open = self.tokens[self.at];
            return Err(Error::new(
                Code::Limit,
                format!(
                    "blocks and lists nest more than {} levels deep",
                    self.limits.nesting
                ),
                Label::new(open.span),
            ));
        }
        self.depth += 1;
        let span = self.container_entries(close, what, &mut part);
        self.depth -= 1;
        span
    }

    fn container_entries(
        &mut self,
        close: TokenKind,
        what: &str,
        part: &mut impl FnMut(&mut Self, Part) -> Result<(), Error>,
    ) -> Result<Span, Error> {
        let open = self.bump();
        let closer = if close == TokenKind::RightBrace {
            "}"
        } else {
            "]"
        };
        let not_closed = || {
            syntax(open.span, format!("{what} is not closed"))
                .with_hint(format!("close it with {closer}"))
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
                            return Err(
                                self.unexpected(found, "expected a comma or the end of the line")
                            );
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
        let ahead = usize::from(
            self.peek()
                .is_some_and(|token| token.kind == TokenKind::Comma),
        );
        self.peek_at(ahead)
            .filter(|token| token.kind == TokenKind::Comment)
            .map(|token| token.span)
    }

    fn skip_comment(&mut self) {
        if self
            .peek()
            .is_some_and(|token| token.kind == TokenKind::Comment)
        {
            self.at += 1;
        }
    }

    /// A `!` mark, which must start its line and have a space after it.
    fn off(&mut self) -> Result<Option<Span>, Error> {
        let Some(mark) = self.peek().filter(|token| token.kind == TokenKind::Off) else {
            return Ok(None);
        };
        let starts_line = self.at == 0 || self.tokens[self.at - 1].kind == TokenKind::Newline;
        if !starts_line {
            return Err(syntax(mark.span, String::from("! must start its line"))
                .with_hint("put what you switch off on a line of its own"));
        }
        if self
            .peek_at(1)
            .is_some_and(|next| next.span.start == mark.span.end)
        {
            return Err(syntax(mark.span, String::from("! needs a space after it"))
                .with_hint("write ! suspend, not !suspend"));
        }
        self.at += 1;
        Ok(Some(mark.span))
    }

    /// What `!` switches off must end its line. One comma or comment may
    /// follow it.
    fn check_off_ends_line(&self) -> Result<(), Error> {
        let mut ahead = 0;
        if self
            .peek()
            .is_some_and(|token| token.kind == TokenKind::Comma)
        {
            ahead = 1;
        }
        match self.peek_at(ahead) {
            None => Ok(()),
            Some(token) if matches!(token.kind, TokenKind::Newline | TokenKind::Comment) => Ok(()),
            Some(token) => Err(syntax(
                token.span,
                String::from("switched-off config must end its line"),
            )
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
        let token = self.tokens.get(self.at + ahead).copied();
        if token.is_none() {
            self.ran_out.set(true);
        }
        token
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
                (
                    Span::new(self.file, end, end),
                    String::from("the end of the file"),
                )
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

/// The version line names a version this parser reads.
fn check_version_number(span: Span, number: i64) -> Result<(), Error> {
    if number == VERSION {
        return Ok(());
    }
    Err(Error::new(
        Code::BadVersion,
        format!("Kugi version {number} is not supported"),
        Label::new(span),
    )
    .with_hint(format!("this implementation reads version {VERSION}")))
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

/// A repeatable key holds plain values only.
fn not_plain(key: &Key, at: Span, problem: &str) -> Error {
    Error::new(
        Code::ShapeChange,
        format!("{} is repeatable, so it {problem}", key.name),
        Label::new(at),
    )
    .with_hint("each line of a repeatable key adds plain values to one list")
}

fn syntax(span: Span, message: String) -> Error {
    Error::new(Code::Syntax, message, Label::new(span))
}
