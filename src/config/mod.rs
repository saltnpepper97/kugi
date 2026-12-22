//! The loaded config: one plain tree merged from every file read.
//!
//! The tree keeps more than JSON can: each value's original type, whether
//! its key is labeled, and where each value was set.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "the loader applies files from its next commit")
)]

mod merge;

use alloc::string::String;
use alloc::vec::Vec;

use crate::source::Span;
use crate::value::Value;

/// A loaded config.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub settings: Table,
}

/// Settings by key, in the order each key first appeared.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    entries: Vec<(String, Item)>,
}

impl Table {
    pub fn get(&self, key: &str) -> Option<&Item> {
        self.entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, item)| item)
    }

    /// Each key and its item, in the order the keys first appeared.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Item)> {
        self.entries.iter().map(|(name, item)| (name.as_str(), item))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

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
    pub data: Data,
    /// The text that last set this value.
    pub origin: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    Value(Value),
    List(Vec<Item>),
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
