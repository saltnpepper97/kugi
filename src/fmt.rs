//! Rewriting a file in the standard layout.
//!
//! Only layout changes. Values, labels and comments keep the text they
//! were written with, so `1h30m` stays `1h30m`, and a file means exactly
//! the same after formatting. Formatting twice gives the same file as
//! formatting once.
//!
//! - Two spaces indent each level.
//! - One space separates key, label, `+` and value, and comes before a
//!   comment at the end of a line.
//! - One-line forms read `{ a 1, b 2 }` and `[1, 2]`, without a trailing
//!   comma. Multi-line forms put each entry on its own line, without
//!   commas.
//! - A block or list keeps the form it was written in, one line or many,
//!   except that one line longer than [`WIDTH`] is split.
//! - Blank lines between entries shrink to one and go away at the start
//!   and end of a block. One blank line follows the version line.

use alloc::string::String;
use alloc::vec::Vec;

use crate::lexer::{Token, TokenKind, tokenize};
use crate::limits::Limits;
use crate::load::LoadError;
use crate::parser::parse;
use crate::parser::syntax::{
    Comments, Directive, DirectiveKind, Element, Entry, Item, Node, NodeKind, Statement,
};
use crate::source::{Sources, Span};
use crate::value::Value;

/// The widest a one-line block or list may make its line before it is
/// split onto lines of its own, in characters.
pub const WIDTH: usize = 100;

const INDENT: &str = "  ";

/// Formats a file's bytes. A file that isn't valid Kugi is not changed,
/// and the error says why.
pub fn format(name: &str, bytes: &[u8]) -> Result<String, LoadError> {
    let mut sources = Sources::new();
    let file = match sources.read(name, bytes) {
        Ok(file) => file,
        Err(error) => return Err(LoadError { error, sources }),
    };
    let parsed = match parse(&sources, file, &Limits::default()) {
        Ok(parsed) => parsed,
        Err(error) => return Err(LoadError { error, sources }),
    };
    let tokens = tokenize(&sources, file).expect("the file parsed, so it lexes");
    let mut writer = Writer {
        text: sources.text(file),
        tokens: &tokens,
        out: String::new(),
    };
    writer.entries(&parsed.document.entries, 0, true);
    Ok(writer.out)
}

struct Writer<'a> {
    text: &'a str,
    tokens: &'a [Token],
    out: String,
}

impl Writer<'_> {
    fn source(&self, span: Span) -> &str {
        &self.text[span.start..span.end]
    }

    /// Writes entries one to a line, keeping single blank lines between
    /// them.
    fn entries(&mut self, entries: &[Entry], depth: usize, top: bool) {
        let mut previous: Option<(&Entry, usize)> = None;
        for entry in entries {
            let (start, end) = extent(entry);
            if let Some((before, before_end)) = previous {
                let after_version = top
                    && matches!(
                        before,
                        Entry::Directive(Directive {
                            kind: DirectiveKind::Version(_),
                            ..
                        })
                    );
                if after_version || self.text[before_end..start].matches('\n').count() > 1 {
                    self.out.push('\n');
                }
            }
            self.entry(entry, depth);
            previous = Some((entry, end));
        }
    }

    fn entry(&mut self, entry: &Entry, depth: usize) {
        match entry {
            Entry::Comment(span) => self.line(depth, self.comment(*span)),
            Entry::Statement(statement) => {
                self.comments_before(&statement.comments, depth);
                let line = self.statement(statement, depth);
                self.finish(depth, line, &statement.comments);
            }
            Entry::Directive(directive) => {
                self.comments_before(&directive.comments, depth);
                let line = self.directive(directive);
                self.finish(depth, line, &directive.comments);
            }
        }
    }

    fn comments_before(&mut self, comments: &Comments, depth: usize) {
        for comment in &comments.before {
            self.line(depth, self.comment(*comment));
        }
    }

    /// Writes an entry's text, which may run over several lines, and the
    /// comment at the end of its last line.
    fn finish(&mut self, depth: usize, mut text: String, comments: &Comments) {
        if let Some(after) = comments.after {
            text.push(' ');
            text.push_str(&self.comment(after));
        }
        self.line(depth, text);
    }

    fn line(&mut self, depth: usize, text: String) {
        for _ in 0..depth {
            self.out.push_str(INDENT);
        }
        self.out.push_str(&text);
        self.out.push('\n');
    }

    fn comment(&self, span: Span) -> String {
        String::from(self.source(span).trim_end())
    }

    fn statement(&self, statement: &Statement, depth: usize) -> String {
        let mut head = String::new();
        if statement.off.is_some() {
            head.push_str("-- ");
        }
        head.push_str(self.source(statement.key.span));
        if let Some(label) = &statement.label {
            head.push(' ');
            head.push_str(self.source(label.span));
        }
        if statement.append.is_some() {
            head.push_str(" +");
        }
        head.push(' ');
        let width = depth * INDENT.len()
            + head.chars().count()
            + statement
                .comments
                .after
                .map_or(0, |after| 1 + self.comment(after).chars().count());
        head.push_str(&self.value(&statement.value, depth, width));
        head
    }

    /// A value, starting partway through a line that is `used` characters
    /// long so far.
    fn value(&self, node: &Node, depth: usize, used: usize) -> String {
        match &node.kind {
            NodeKind::Scalar(Value::String(_)) if self.source(node.span).starts_with("\"\"\"") => {
                self.multiline(node.span, depth)
            }
            NodeKind::Scalar(_) => String::from(self.source(node.span)),
            NodeKind::Block(entries) if entries.is_empty() => String::from("{}"),
            NodeKind::List(elements) if elements.is_empty() => String::from("[]"),
            _ => match self.one_line(node) {
                Some(line) if used + line.chars().count() <= WIDTH => line,
                _ => self.lines(node, depth),
            },
        }
    }

    /// The one-line form of a block or list written on one line, if it
    /// has one.
    fn one_line(&self, node: &Node) -> Option<String> {
        if self.source(node.span).contains('\n') {
            return None;
        }
        self.inline(node)
    }

    fn inline(&self, node: &Node) -> Option<String> {
        let parts: Option<Vec<String>> = match &node.kind {
            NodeKind::Scalar(_) => return Some(String::from(self.source(node.span))),
            NodeKind::Block(entries) => entries
                .iter()
                .map(|entry| match entry {
                    Entry::Statement(statement) if statement.comments == Comments::default() => {
                        let mut part = String::from(self.source(statement.key.span));
                        if let Some(label) = &statement.label {
                            part.push(' ');
                            part.push_str(self.source(label.span));
                        }
                        if statement.append.is_some() {
                            part.push_str(" +");
                        }
                        part.push(' ');
                        part.push_str(&self.inline(&statement.value)?);
                        Some(part)
                    }
                    _ => None,
                })
                .collect(),
            NodeKind::List(elements) => elements
                .iter()
                .map(|element| match element {
                    Element::Item(item) if item.comments == Comments::default() => {
                        self.inline(&item.value)
                    }
                    _ => None,
                })
                .collect(),
        };
        let parts = parts?;
        Some(match &node.kind {
            NodeKind::Block(_) if parts.is_empty() => String::from("{}"),
            NodeKind::Block(_) => alloc::format!("{{ {} }}", parts.join(", ")),
            _ => alloc::format!("[{}]", parts.join(", ")),
        })
    }

    /// A block or list with each entry on its own line. The closing
    /// bracket lines up with the line that opened it.
    fn lines(&self, node: &Node, depth: usize) -> String {
        let mut inner = Writer {
            text: self.text,
            tokens: self.tokens,
            out: String::new(),
        };
        let close = match &node.kind {
            NodeKind::Block(entries) => {
                inner.entries(entries, depth + 1, false);
                '}'
            }
            NodeKind::List(elements) => {
                inner.elements(elements, depth + 1);
                ']'
            }
            NodeKind::Scalar(_) => unreachable!("scalars have no lines"),
        };
        let open = if close == '}' { '{' } else { '[' };
        let mut text = String::new();
        text.push(open);
        text.push('\n');
        text.push_str(&inner.out);
        for _ in 0..depth {
            text.push_str(INDENT);
        }
        text.push(close);
        text
    }

    fn elements(&mut self, elements: &[Element], depth: usize) {
        let mut previous_end: Option<usize> = None;
        for element in elements {
            let (start, end) = match element {
                Element::Comment(span) => (span.start, span.end),
                Element::Item(item) => item_extent(item),
            };
            if previous_end.is_some_and(|before| self.text[before..start].matches('\n').count() > 1)
            {
                self.out.push('\n');
            }
            match element {
                Element::Comment(span) => self.line(depth, self.comment(*span)),
                Element::Item(item) => {
                    self.comments_before(&item.comments, depth);
                    let mut line = String::new();
                    if item.off.is_some() {
                        line.push_str("-- ");
                    }
                    let used = depth * INDENT.len() + line.len();
                    line.push_str(&self.value(&item.value, depth, used));
                    self.finish(depth, line, &item.comments);
                }
            }
            previous_end = Some(end);
        }
    }

    /// A multi-line string moved to a new indent. Its lines keep their
    /// indent relative to the closing `"""`, so its text doesn't change.
    fn multiline(&self, span: Span, depth: usize) -> String {
        let source = self.source(span);
        let body_start = source
            .find('\n')
            .expect("multi-line strings start a new line")
            + 1;
        let closing_start = source
            .rfind('\n')
            .expect("multi-line strings end on their own line")
            + 1;
        let old_indent = &source[closing_start..source.len() - 3];
        let mut new_indent = String::new();
        for _ in 0..depth {
            new_indent.push_str(INDENT);
        }
        let mut text = String::from("\"\"\"\n");
        if body_start < closing_start {
            for line in source[body_start..closing_start - 1].split('\n') {
                if !line.trim().is_empty() {
                    text.push_str(&new_indent);
                    text.push_str(
                        line.strip_prefix(old_indent)
                            .expect("the parser checked the indent"),
                    );
                }
                text.push('\n');
            }
        }
        text.push_str(&new_indent);
        text.push_str("\"\"\"");
        text
    }

    /// A directive's words with single spaces, and `?` against `include`.
    fn directive(&self, directive: &Directive) -> String {
        let mut text = String::new();
        if directive.off.is_some() {
            text.push_str("-- ");
        }
        let span = directive.span;
        let words = self
            .tokens
            .iter()
            .filter(|token| token.span.start >= span.start && token.span.end <= span.end);
        for (index, token) in words.enumerate() {
            if index > 0 && token.kind != TokenKind::Question {
                text.push(' ');
            }
            text.push_str(self.source(token.span));
        }
        text
    }
}

/// Where an entry starts and ends in the text, comments included.
fn extent(entry: &Entry) -> (usize, usize) {
    match entry {
        Entry::Comment(span) => (span.start, span.end),
        Entry::Statement(statement) => {
            let start = statement.off.unwrap_or(statement.key.span).start;
            around(&statement.comments, start, statement.value.span.end)
        }
        Entry::Directive(directive) => {
            let start = directive.off.unwrap_or(directive.span).start;
            around(&directive.comments, start, directive.span.end)
        }
    }
}

fn item_extent(item: &Item) -> (usize, usize) {
    let start = item.off.unwrap_or(item.value.span).start;
    around(&item.comments, start, item.value.span.end)
}

fn around(comments: &Comments, start: usize, end: usize) -> (usize, usize) {
    let start = comments.before.first().map_or(start, |first| first.start);
    let end = comments.after.map_or(end, |after| after.end);
    (start, end)
}
