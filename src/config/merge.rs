//! Applying a file's settings on top of what earlier files set.
//!
//! Blocks merge key by key and labeled entries label by label. Any other
//! value replaces the earlier one, lists included, and `key + [...]` adds
//! to the earlier list. A key keeps the position where it first appeared.
//! Switched-off config is skipped: the app never sees it.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::{Config, Data, Item, Table};
use crate::error::{Code, Error, Label};
use crate::parser::syntax::{Element, Entry, Node, NodeKind, Statement};
use crate::source::Span;

impl Config {
    /// Applies one top-level statement on top of this config.
    pub(crate) fn apply_statement(&mut self, statement: &Statement) -> Result<(), Error> {
        if statement.off.is_some() {
            return Ok(());
        }
        apply_statement(&mut self.settings, statement)
    }
}

fn apply_entries(table: &mut Table, entries: &[Entry]) -> Result<(), Error> {
    for entry in entries {
        if let Entry::Statement(statement) = entry {
            if statement.off.is_none() {
                apply_statement(table, statement)?;
            }
        }
    }
    Ok(())
}

fn apply_statement(table: &mut Table, statement: &Statement) -> Result<(), Error> {
    let key = &statement.key.name;
    let Some(label) = &statement.label else {
        return match table.get_mut(key) {
            Some(existing) if matches!(existing.data, Data::Labeled(_)) => Err(shape_change(
                key,
                existing,
                "an unlabeled value",
                statement.key.span,
            )),
            Some(existing) => set(existing, statement, key),
            None => {
                let item = new_item(statement)?;
                table.push(key.clone(), item);
                Ok(())
            }
        };
    };

    if table.get(key).is_none() {
        let group = Item {
            data: Data::Labeled(Table::default()),
            origin: statement.key.span,
        };
        table.push(key.clone(), group);
    }
    let existing = table.get_mut(key).expect("added above if missing");
    let Data::Labeled(group) = &mut existing.data else {
        return Err(shape_change(
            key,
            existing,
            "labeled entries",
            statement.key.span,
        ));
    };
    let name = format!("{key} {:?}", label.text);
    match group.get_mut(&label.text) {
        Some(existing) => set(existing, statement, &name),
        None => {
            let item = new_item(statement)?;
            group.push(label.text.clone(), item);
            Ok(())
        }
    }
}

/// Applies a statement on top of an earlier item for the same key.
fn set(existing: &mut Item, statement: &Statement, name: &str) -> Result<(), Error> {
    let node = &statement.value;
    if let Some(plus) = statement.append {
        let Data::List(items) = &mut existing.data else {
            return Err(Error::new(
                Code::AppendNotList,
                format!("{name} is not a list, so + can't add to it"),
                Label::new(plus),
            )
            .with_related(Label::new(existing.origin).with_text("set here")));
        };
        items.extend(list_items(node)?);
        return Ok(());
    }
    match (&mut existing.data, &node.kind) {
        (Data::Block(table), NodeKind::Block(entries)) => apply_entries(table, entries),
        (Data::Block(_), _) => Err(shape_change(name, existing, "a value", statement.key.span)),
        (_, NodeKind::Block(_)) => Err(shape_change(name, existing, "a block", statement.key.span)),
        _ => {
            existing.data = data(node)?;
            existing.origin = statement.key.span;
            Ok(())
        }
    }
}

/// The item a statement sets when nothing earlier set its key. Appending
/// to nothing gives just the new items.
fn new_item(statement: &Statement) -> Result<Item, Error> {
    Ok(Item {
        data: data(&statement.value)?,
        origin: statement.key.span,
    })
}

fn data(node: &Node) -> Result<Data, Error> {
    Ok(match &node.kind {
        NodeKind::Scalar(value) => Data::Value(value.clone()),
        NodeKind::List(_) => Data::List(list_items(node)?),
        NodeKind::Block(entries) => {
            let mut table = Table::default();
            apply_entries(&mut table, entries)?;
            Data::Block(table)
        }
    })
}

/// The live items of a list node.
fn list_items(node: &Node) -> Result<Vec<Item>, Error> {
    let NodeKind::List(elements) = &node.kind else {
        unreachable!("the parser only appends lists");
    };
    let mut items = Vec::new();
    for element in elements {
        if let Element::Item(item) = element {
            if item.off.is_none() {
                items.push(Item {
                    data: data(&item.value)?,
                    origin: item.value.span,
                });
            }
        }
    }
    Ok(items)
}

/// A later file changed a block to a plain value, the reverse, or whether
/// a key is labeled.
fn shape_change(name: &str, existing: &Item, new: &str, at: Span) -> Error {
    let old = existing.data.shape();
    Error::new(
        Code::ShapeChange,
        format!("{name} changes from {old} to {new}"),
        Label::new(at).with_text(format!("set as {new} here")),
    )
    .with_related(Label::new(existing.origin).with_text(format!("first set as {old} here")))
    .with_hint(String::from(
        "a later file can change a value, but not its shape",
    ))
}
