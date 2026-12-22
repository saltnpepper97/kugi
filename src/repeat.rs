//! Keys an app lets a block repeat.
//!
//! Each line of a repeatable key adds to one list, and later files add to
//! it too. An empty list clears what came before. Every other key may be
//! written once per block.

use alloc::string::String;
use alloc::vec::Vec;

/// The keys that may be written more than once in a block.
///
/// A key is named by its path of keys, like `autostart.once`. Labels are
/// left out, so `profile.inhibit-apps` names the key under every profile.
///
/// ```
/// let options = kugi::Options {
///     repeatable: kugi::Repeatable::new(["autostart.once", "autostart.always"]),
///     ..kugi::Options::default()
/// };
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repeatable {
    /// The paths of the repeatable keys.
    pub keys: Vec<String>,
    /// For tools that don't know the app's keys: a plain key written twice
    /// in one block is a warning instead of an error, and reads as a list.
    /// Apps leave this off.
    pub guess: bool,
}

impl Repeatable {
    /// The keys at these paths.
    pub fn new<I>(keys: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        Self {
            keys: keys.into_iter().map(Into::into).collect(),
            guess: false,
        }
    }

    /// Whether the key at `path` is repeatable.
    pub fn contains(&self, path: &str) -> bool {
        self.keys.iter().any(|key| key == path)
    }
}

/// The path of `key` inside the keys of `parents`.
pub(crate) fn path_of(parents: &str, key: &str) -> String {
    if parents.is_empty() {
        String::from(key)
    } else {
        let mut path = String::from(parents);
        path.push('.');
        path.push_str(key);
        path
    }
}
