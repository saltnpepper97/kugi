//! The syntax tree: every statement and value in a file, in order, with
//! where each one was written.

use alloc::string::String;
use alloc::vec::Vec;

use crate::source::Span;
use crate::value::Value;

/// A parsed file.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// The file's entries, in order.
    pub entries: Vec<Entry>,
}

/// One top-level or block entry.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    /// A setting, like `debounce 5s`.
    Statement(Statement),
    /// A `::` line. Directives appear only at the top level.
    Directive(Directive),
    /// A comment that belongs to no statement.
    Comment(Span),
}

/// The comments that belong to an entry. Tools move them with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comments {
    /// Comments on the lines directly above, with no blank line between.
    pub before: Vec<Span>,
    /// A comment at the end of the entry's last line.
    pub after: Option<Span>,
}

/// A key, its label if it has one, and what it is set to.
#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    /// The comments that belong to the statement.
    pub comments: Comments,
    /// The `--` when the statement is switched off.
    pub off: Option<Span>,
    /// The key being set.
    pub key: Key,
    /// The label, like `"gaming"` in `profile "gaming" { … }`.
    pub label: Option<Label>,
    /// The `+` when the statement adds to a list instead of setting it.
    pub append: Option<Span>,
    /// What the key is set to.
    pub value: Node,
}

#[derive(Clone, Debug, PartialEq)]
/// A key and where it was written.
pub struct Key {
    /// The key's name, like `lock-screen`.
    pub name: String,
    /// Where the key was written.
    pub span: Span,
}

/// The quoted name of one entry in a group, like `"gaming"` in
/// `profile "gaming" { … }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// The label's text, with escapes read.
    pub text: String,
    /// Where the label was written, quotes included.
    pub span: Span,
}

/// A value and the text it covers.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// What the value is.
    pub kind: NodeKind,
    /// The text the value covers.
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
/// What a value is.
pub enum NodeKind {
    /// A value written as one token.
    Scalar(Value),
    /// `{ … }` and its entries, in the order they were written.
    Block(Vec<Entry>),
    /// `[ … ]` and its elements, in the order they were written.
    List(Vec<Element>),
}

/// One element of a list.
#[derive(Clone, Debug, PartialEq)]
pub enum Element {
    /// A value.
    Item(Item),
    /// A comment that belongs to no value.
    Comment(Span),
}

/// A value in a list.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The comments that belong to the item.
    pub comments: Comments,
    /// The `--` when the item is switched off.
    pub off: Option<Span>,
    /// The value.
    pub value: Node,
}

/// An instruction to the loader.
#[derive(Clone, Debug, PartialEq)]
pub struct Directive {
    /// The comments that belong to the directive.
    pub comments: Comments,
    /// The `--` when the directive is switched off.
    pub off: Option<Span>,
    /// Which directive it is.
    pub kind: DirectiveKind,
    /// From `::` to the end of the directive.
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
/// The directives Kugi knows.
pub enum DirectiveKind {
    /// `:: version 1`: the Kugi language version.
    Version(i64),
    /// `:: schema "stasis" 2`: the schema this file follows.
    Schema {
        /// The schema's name.
        name: String,
        /// The schema's version.
        version: i64,
    },
    /// `:: defines "stasis" 2`: marks a schema file.
    Defines {
        /// The schema's name.
        name: String,
        /// The schema's version.
        version: i64,
    },
    /// `:: include "path"`, or `include?` when a missing file is skipped.
    Include {
        /// The path, as written.
        path: String,
        /// The quoted path, where include errors point.
        path_span: Span,
        /// Whether a missing file is skipped.
        optional: bool,
    },
}
