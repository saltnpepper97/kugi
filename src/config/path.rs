//! Paths to one value, like `lock-screen.timeout` or
//! `profile.gaming.debounce`: parts joined by dots.
//!
//! The tree says whether each part is a key or a label, because a key is
//! never both labeled and unlabeled, so labels need no quotes. A part in
//! quotes may hold dots and spaces, like `output."HDMI-A.1"`, and the
//! quotes also mark it as a label where the tree can't say.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use super::{Config, Data, Item, Table};
use crate::lexer::is_key;

/// A parsed path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Path {
    parts: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Part {
    text: String,
    quoted: bool,
}

impl Part {
    /// The part as a path writes it.
    fn shown(&self) -> String {
        if self.quoted {
            format!("{:?}", self.text)
        } else {
            self.text.clone()
        }
    }
}

/// Why a path couldn't be read, or why it names nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathError {
    /// Whether the path is written wrong or names nothing.
    pub kind: PathErrorKind,
    /// What is wrong, in words.
    pub message: String,
    /// What would help, such as the labels that do exist.
    pub hint: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Why a path names nothing.
pub enum PathErrorKind {
    /// The path is written wrong, whatever the config holds.
    Malformed,
    /// The path is well written but names nothing in this config.
    Missing,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(hint) = &self.hint {
            write!(f, "\n  = hint: {hint}")?;
        }
        Ok(())
    }
}

fn malformed(message: String) -> PathError {
    PathError {
        kind: PathErrorKind::Malformed,
        message,
        hint: None,
    }
}

fn missing(message: String) -> PathError {
    PathError {
        kind: PathErrorKind::Missing,
        message,
        hint: None,
    }
}

impl Path {
    /// Reads a path. A plain part runs to the next dot and can't hold
    /// quotes or spaces. A quoted part may use `\"` and `\\`.
    pub(crate) fn parse(text: &str) -> Result<Path, PathError> {
        let mut parts = Vec::new();
        let mut rest = text;
        loop {
            let part = if let Some(quoted) = rest.strip_prefix('"') {
                let (label, after) = quoted_part(quoted).ok_or_else(|| {
                    malformed(format!("{text} has a part without its closing \""))
                })?;
                rest = after;
                Part {
                    text: label,
                    quoted: true,
                }
            } else {
                let end = rest.find('.').unwrap_or(rest.len());
                let plain = &rest[..end];
                if plain.is_empty() {
                    return Err(malformed(format!("{text} has an empty part")));
                }
                if plain.contains(|c: char| c == '"' || c.is_whitespace()) {
                    return Err(PathError {
                        kind: PathErrorKind::Malformed,
                        message: format!("{plain} needs quotes around it"),
                        hint: Some(String::from(
                            "quote a part with spaces, like bind.\"Super + q\"",
                        )),
                    });
                }
                rest = &rest[end..];
                Part {
                    text: String::from(plain),
                    quoted: false,
                }
            };
            parts.push(part);
            match rest.strip_prefix('.') {
                Some(after) => rest = after,
                None if rest.is_empty() => return Ok(Path { parts }),
                None => {
                    return Err(malformed(format!(
                        "{text} needs a . after each quoted part"
                    )));
                }
            }
        }
    }
}

/// A quoted part's text and what follows its closing quote.
fn quoted_part(quoted: &str) -> Option<(String, &str)> {
    let mut text = String::new();
    let mut chars = quoted.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Some((text, &quoted[at + 1..])),
            '\\' => text.push(chars.next()?.1),
            c => text.push(c),
        }
    }
    None
}

impl Config {
    /// The item a path like `lock-screen.timeout` or
    /// `profile.gaming.debounce` names.
    pub fn get(&self, path: &str) -> Result<&Item, PathError> {
        let path = Path::parse(path)?;
        let mut table = &self.settings;
        let mut labeled = false;
        let mut walked = String::new();
        let mut found: Option<&Item> = None;
        for part in &path.parts {
            if let Some(item) = found {
                (table, labeled) = match &item.data {
                    Data::Block(inner) => (inner, false),
                    Data::Labeled(inner) => (inner, true),
                    _ => {
                        return Err(missing(format!(
                            "{walked} is a value, so nothing is inside it"
                        )));
                    }
                };
            }
            if !labeled {
                check_key(part, &walked)?;
            }
            let parent = walked.clone();
            if !walked.is_empty() {
                walked.push('.');
            }
            walked.push_str(&part.shown());
            found = Some(table.get(&part.text).ok_or_else(|| PathError {
                kind: PathErrorKind::Missing,
                message: format!("{walked} is not set"),
                hint: labeled.then(|| labels(&parent, table)),
            })?);
        }
        Ok(found.expect("a parsed path has at least one part"))
    }
}

/// Checks a part where the tree has keys, not labels.
fn check_key(part: &Part, walked: &str) -> Result<(), PathError> {
    if part.quoted {
        let message = match walked {
            "" => format!("a path starts with a key, not the label {}", part.shown()),
            _ => format!("{walked} is not labeled, so write {walked}.{}", part.text),
        };
        return Err(missing(message));
    }
    if !is_key(&part.text) {
        return Err(missing(format!(
            "{} is not a key; keys are lowercase kebab-case",
            part.text
        )));
    }
    Ok(())
}

/// The labels under a labeled key, for a hint.
fn labels(key: &str, table: &Table) -> String {
    let names: Vec<String> = table
        .iter()
        .map(|(label, _)| {
            let plain = !label.is_empty()
                && !label.contains(|c: char| c == '.' || c == '"' || c.is_whitespace());
            if plain {
                String::from(label)
            } else {
                format!("{label:?}")
            }
        })
        .collect();
    match names.as_slice() {
        [only] => format!("the only label under {key} is {only}"),
        [rest @ .., last] => format!("the labels under {key} are {} and {last}", rest.join(", ")),
        [] => format!("{key} has no labels yet"),
    }
}
