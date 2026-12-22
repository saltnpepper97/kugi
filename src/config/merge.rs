//! Applying a file's settings on top of what earlier files set.
//!
//! Blocks merge key by key and labeled entries label by label. Any other
//! value replaces the earlier one, lists included, except that each line
//! of a repeatable key adds to its list and an empty list clears it. A
//! key keeps the position where it first appeared. Switched-off config is
//! skipped: the app never sees it.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::{Config, Data, Item, Table};
use crate::error::{Code, Error, Label};
use crate::parser::check::{Type, mixed};
use crate::parser::syntax::{Element, Entry, Node, NodeKind, Statement};
use crate::repeat::path_of;
use crate::source::Span;

/// Where a statement sits: the keys of the blocks around it, and the
/// paths of the keys that repeat.
#[derive(Clone, Copy)]
struct At<'a> {
    parents: &'a str,
    repeatable: &'a [String],
}

impl Config {
    /// Applies one top-level statement on top of this config. The keys
    /// at the paths in `repeatable` add to lists instead of replacing.
    pub(crate) fn apply_statement(
        &mut self,
        statement: &Statement,
        repeatable: &[String],
    ) -> Result<(), Error> {
        if statement.off.is_some() {
            return Ok(());
        }
        let at = At {
            parents: "",
            repeatable,
        };
        apply_statement(&mut self.settings, statement, at)
    }
}

fn apply_entries(table: &mut Table, entries: &[Entry], at: At<'_>) -> Result<(), Error> {
    for entry in entries {
        if let Entry::Statement(statement) = entry
            && statement.off.is_none()
        {
            apply_statement(table, statement, at)?;
        }
    }
    Ok(())
}

fn apply_statement(table: &mut Table, statement: &Statement, at: At<'_>) -> Result<(), Error> {
    let key = &statement.key.name;
    let path = path_of(at.parents, key);
    let inner = At {
        parents: &path,
        ..at
    };
    if statement.label.is_none() && at.repeatable.contains(&path) {
        return repeat(table, statement, inner);
    }
    let Some(label) = &statement.label else {
        return match table.get_mut(key) {
            Some(existing) if matches!(existing.data, Data::Labeled(_)) => Err(shape_change(
                key,
                existing,
                "an unlabeled value",
                statement.key.span,
            )),
            Some(existing) => set(existing, statement, key, inner),
            None => {
                let item = new_item(statement, inner)?;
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
        Some(existing) => set(existing, statement, &name, inner),
        None => {
            let item = new_item(statement, inner)?;
            group.push(label.text.clone(), item);
            Ok(())
        }
    }
}

/// Adds a repeatable key's line to its list. An empty list clears what
/// earlier lines and files added.
fn repeat(table: &mut Table, statement: &Statement, at: At<'_>) -> Result<(), Error> {
    let key = &statement.key.name;
    let node = &statement.value;
    let added = match &node.kind {
        NodeKind::List(_) => list_items(node, at)?,
        _ => Vec::from([Item {
            data: data(node, at)?,
            origin: node.span,
        }]),
    };
    let clears = matches!(&node.kind, NodeKind::List(elements) if elements.is_empty());
    if table.get(key).is_none() {
        let list = Item {
            data: Data::List(Vec::new()),
            origin: statement.key.span,
        };
        table.push(key.clone(), list);
    }
    let existing = table.get_mut(key).expect("added above if missing");
    // A key guessed repeatable may hold one value from an earlier file.
    if let Data::Value(_) = existing.data {
        let earlier = existing.clone();
        existing.data = Data::List(Vec::from([earlier]));
    }
    let Data::List(items) = &mut existing.data else {
        return Err(shape_change(key, existing, "a list", statement.key.span));
    };
    if clears {
        items.clear();
    }
    for item in added {
        let Data::Value(value) = &item.data else {
            return Err(Error::new(
                Code::ShapeChange,
                format!("{key} is repeatable, so its items are plain values"),
                Label::new(item.origin),
            )
            .with_hint("each line of a repeatable key adds plain values to one list"));
        };
        if let Some(Item {
            data: Data::Value(first),
            origin,
        }) = items.first()
            && Type::of(first) != Type::of(value)
        {
            return Err(
                mixed(Type::of(first), *origin, Type::of(value), item.origin).with_hint(
                    "every line of a repeatable key adds to one list, so they share one type",
                ),
            );
        }
        items.push(item);
    }
    existing.origin = statement.key.span;
    Ok(())
}

/// Applies a statement on top of an earlier item for the same key.
fn set(existing: &mut Item, statement: &Statement, name: &str, at: At<'_>) -> Result<(), Error> {
    let node = &statement.value;
    match (&mut existing.data, &node.kind) {
        (Data::Block(table), NodeKind::Block(entries)) => apply_entries(table, entries, at),
        (Data::Block(_), _) => Err(shape_change(name, existing, "a value", statement.key.span)),
        (_, NodeKind::Block(_)) => Err(shape_change(name, existing, "a block", statement.key.span)),
        _ => {
            existing.data = data(node, at)?;
            existing.origin = statement.key.span;
            Ok(())
        }
    }
}

/// The item a statement sets when nothing earlier set its key.
fn new_item(statement: &Statement, at: At<'_>) -> Result<Item, Error> {
    Ok(Item {
        data: data(&statement.value, at)?,
        origin: statement.key.span,
    })
}

fn data(node: &Node, at: At<'_>) -> Result<Data, Error> {
    Ok(match &node.kind {
        NodeKind::Scalar(value) => Data::Value(value.clone()),
        NodeKind::List(_) => Data::List(list_items(node, at)?),
        NodeKind::Block(entries) => {
            let mut table = Table::default();
            apply_entries(&mut table, entries, at)?;
            Data::Block(table)
        }
    })
}

/// The live items of a list node.
fn list_items(node: &Node, at: At<'_>) -> Result<Vec<Item>, Error> {
    let NodeKind::List(elements) = &node.kind else {
        unreachable!("only lists have items");
    };
    let mut items = Vec::new();
    for element in elements {
        if let Element::Item(item) = element
            && item.off.is_none()
        {
            items.push(Item {
                data: data(&item.value, at)?,
                origin: item.value.span,
            });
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
