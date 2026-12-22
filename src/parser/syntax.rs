//! The syntax tree: every statement and value in a file, in order, with
//! where each one was written.

use alloc::string::String;
use alloc::vec::Vec;

use crate::source::Span;
use crate::value::Value;

/// A parsed file.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub entries: Vec<Entry>,
}

/// One top-level or block entry.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Statement(Statement),
    /// A comment that belongs to no statement.
    Comment(Span),
}

/// A key, its label if it has one, and what it is set to.
#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    /// The `--` when the statement is switched off.
    pub off: Option<Span>,
    pub key: Key,
    pub label: Option<Label>,
    /// The `+` when the statement adds to a list instead of setting it.
    pub append: Option<Span>,
    pub value: Node,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub name: String,
    pub span: Span,
}

/// The quoted name of one entry in a group, like `"gaming"` in
/// `profile "gaming" { … }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub span: Span,
}

/// A value and the text it covers.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub kind: NodeKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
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
    Item(Item),
    /// A comment that belongs to no value.
    Comment(Span),
}

/// A value in a list.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The `--` when the item is switched off.
    pub off: Option<Span>,
    pub value: Node,
}
