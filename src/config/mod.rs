//! The loaded config: one plain tree merged from every file read.
//!
//! The tree keeps more than JSON can: each value's original type, whether
//! its key is labeled, and where each value was set.

mod json;
mod merge;

pub(crate) use merge::Keys;
mod path;

pub use path::{PathError, PathErrorKind};

use alloc::string::String;
use alloc::vec::Vec;

use crate::source::Span;
use crate::value::Value;

/// A loaded config.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    /// The top-level settings.
    pub settings: Table,
}

/// Settings by key, in the order each key first appeared.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    entries: Vec<(String, Item)>,
}

impl Table {
    /// The item set for `key`, if any.
    pub fn get(&self, key: &str) -> Option<&Item> {
        self.entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, item)| item)
    }

    /// Each key and its item, in the order the keys first appeared.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Item)> {
        self.entries
            .iter()
            .map(|(name, item)| (name.as_str(), item))
    }

    /// How many keys the table holds.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the table holds no keys.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut Item> {
        self.entries
            .iter_mut()
            .find(|(name, _)| name == key)
            .map(|(_, item)| item)
    }

    /// Adds a new key last.
    fn push(&mut self, key: String, item: Item) {
        self.entries.push((key, item));
    }
}

/// A value in the tree and where it was set.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// What the item holds.
    pub data: Data,
    /// The text that last set this value.
    pub origin: Span,
}

#[derive(Clone, Debug, PartialEq)]
/// What an item holds.
pub enum Data {
    /// A single value.
    Value(Value),
    /// A list of items.
    List(Vec<Item>),
    /// A block of settings.
    Block(Table),
    /// Labeled entries, keyed by label in the order each first appeared.
    Labeled(Table),
}

impl Data {
    /// How the data is named in messages.
    fn shape(&self) -> &'static str {
        match self {
            Data::Value(_) | Data::List(_) => "a value",
            Data::Block(_) => "a block",
            Data::Labeled(_) => "labeled entries",
        }
    }
}
