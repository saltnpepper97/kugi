//! Paths to one value, like `lock-screen.timeout` or
//! `profile."gaming".debounce`: keys joined by dots, labels in quotes.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use super::{Config, Data, Item};
use crate::lexer::is_key;

/// A parsed path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    parts: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Key(String),
    Label(String),
}

/// Why a path couldn't be read, or why it names nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathError {
    pub message: String,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

fn path_error(message: String) -> PathError {
    PathError { message }
}

impl Path {
    /// Reads a path. Labels are quoted and may use `\"` and `\\`.
    pub fn parse(text: &str) -> Result<Path, PathError> {
        let mut parts = Vec::new();
        let mut rest = text;
        loop {
            let part = if let Some(quoted) = rest.strip_prefix('"') {
                let (label, after) = label(quoted)
                    .ok_or_else(|| path_error(format!("{text} has a label without its closing \"")))?;
                rest = after;
                Part::Label(label)
            } else {
                let end = rest.find('.').unwrap_or(rest.len());
                let key = &rest[..end];
                if !is_key(key) {
                    let message = match key {
                        "" => format!("{text} has an empty part"),
                        _ if key.contains('"') => format!("{key} needs its label in a part of its own, like profile.\"gaming\""),
                        _ => format!("{key} is not a key; keys are lowercase kebab-case"),
                    };
                    return Err(path_error(message));
                }
                rest = &rest[end..];
                Part::Key(String::from(key))
            };
            parts.push(part);
            match rest.strip_prefix('.') {
                Some(after) => rest = after,
                None if rest.is_empty() => return Ok(Path { parts }),
                None => return Err(path_error(format!("{text} needs a . after each label"))),
            }
        }
    }
}

/// A quoted label's text and what follows its closing quote.
fn label(quoted: &str) -> Option<(String, &str)> {
    let mut label = String::new();
    let mut chars = quoted.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Some((label, &quoted[at + 1..])),
            '\\' => label.push(chars.next()?.1),
            c => label.push(c),
        }
    }
    None
}

impl Config {
    /// The item a path names.
    pub fn get(&self, path: &Path) -> Result<&Item, PathError> {
        let mut table = &self.settings;
        let mut item: Option<&Item> = None;
        let mut walked = String::new();
        for part in &path.parts {
            if let Some(current) = item {
                table = match (&current.data, part) {
                    (Data::Block(inner), Part::Key(_)) | (Data::Labeled(inner), Part::Label(_)) => inner,
                    (Data::Labeled(_), Part::Key(key)) => {
                        return Err(path_error(format!("{walked} is labeled, so write {walked}.\"{key}\"")));
                    }
                    (Data::Block(_), Part::Label(label)) => {
                        return Err(path_error(format!("{walked} is not labeled, so write {walked}.{label}")));
                    }
                    _ => return Err(path_error(format!("{walked} is a value, so nothing is inside it"))),
                };
            } else if let Part::Label(label) = part {
                return Err(path_error(format!("a path starts with a key, not the label \"{label}\"")));
            }
            let (name, shown) = match part {
                Part::Key(key) => (key, key.clone()),
                Part::Label(label) => (label, format!("{label:?}")),
            };
            if !walked.is_empty() {
                walked.push('.');
            }
            walked.push_str(&shown);
            item = Some(table.get(name).ok_or_else(|| path_error(format!("{walked} is not set")))?);
        }
        Ok(item.expect("a parsed path has at least one part"))
    }
}
