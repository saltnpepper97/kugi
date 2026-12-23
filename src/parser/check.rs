//! Checks between the entries of one block or list in one file.
//!
//! Each check runs as an entry starts, so problems surface in file order.
//! Switched-off settings don't count against live ones, and problems among
//! switched-off config are warnings, so they never stop a file loading.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::error::{Code, Error, Label};
use crate::source::Span;
use crate::value::Value;

/// The keys one block has seen, kept apart for live and switched-off
/// entries.
#[derive(Default)]
pub(super) struct Keys {
    live: BTreeMap<String, Seen>,
    off: BTreeMap<String, Seen>,
}

/// The first entry for a key, and the labels it has used.
struct Seen {
    labeled: bool,
    first: Span,
    labels: BTreeMap<String, Span>,
}

/// Where an entry sits: whether it carries `!` itself, and whether it is
/// inside a block or list that is switched off.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub(super) off: bool,
    pub(super) inside_off: bool,
}

impl Place {
    /// Problems with switched-off config are warnings.
    pub(crate) fn report(self, error: Error, warnings: &mut Vec<Error>) -> Result<(), Error> {
        if self.off || self.inside_off {
            warnings.push(error.as_warning());
            Ok(())
        } else {
            Err(error)
        }
    }
}

impl Keys {
    /// Checks a new entry's key and label against the block so far.
    ///
    /// With `guess`, a live unlabeled key written twice is returned
    /// instead of reported, since the key may be repeatable: the caller
    /// decides once it has read the value.
    pub(super) fn check(
        &mut self,
        key: &str,
        key_span: Span,
        label: Option<(&str, Span)>,
        place: Place,
        guess: bool,
        warnings: &mut Vec<Error>,
    ) -> Result<Option<Error>, Error> {
        let labeled = label.is_some();

        // A key is either always labeled or never, whether its entries
        // are live or switched off.
        let other = [self.live.get(key), self.off.get(key)]
            .into_iter()
            .flatten()
            .find(|seen| seen.labeled != labeled);
        if let Some(seen) = other {
            let error = Error::new(
                Code::MixedLabels,
                format!("{key} is both labeled and unlabeled"),
                Label::new(key_span),
            )
            .with_related(Label::new(seen.first).with_text("first written here"));
            let both_live = !place.off
                && self
                    .live
                    .get(key)
                    .is_some_and(|live| live.labeled != labeled);
            return if both_live {
                place.report(error, warnings).map(|()| None)
            } else {
                warnings.push(error.as_warning());
                Ok(None)
            };
        }

        // Switched-off entries never clash with live ones.
        let seen = if place.off {
            &mut self.off
        } else {
            &mut self.live
        };
        let Some(entry) = seen.get_mut(key) else {
            let mut labels = BTreeMap::new();
            if let Some((label, span)) = label {
                labels.insert(String::from(label), span);
            }
            seen.insert(
                String::from(key),
                Seen {
                    labeled,
                    first: key_span,
                    labels,
                },
            );
            return Ok(None);
        };
        let first = match label {
            None => entry.first,
            Some((label, span)) => match entry.labels.get(label) {
                Some(&first) => first,
                None => {
                    entry.labels.insert(String::from(label), span);
                    return Ok(None);
                }
            },
        };
        let name = match label {
            Some((label, _)) => format!("{key} {label:?}"),
            None => String::from(key),
        };
        let error = Error::new(
            Code::DuplicateKey,
            format!("{name} is defined twice"),
            Label::new(key_span).with_text("defined again here"),
        )
        .with_related(Label::new(first).with_text("first defined here"))
        .with_hint("merge them, or switch one off with !");
        if guess && label.is_none() && !place.off && !place.inside_off {
            return Ok(Some(error));
        }
        place.report(error, warnings).map(|()| None)
    }
}

/// The type the first live item of one list set, and switched-off items
/// seen before it.
#[derive(Default)]
pub(super) struct ItemTypes {
    live: Option<(Type, Span)>,
    early_off: Vec<(Type, Span)>,
}

impl ItemTypes {
    /// Checks a new item's type against the list so far. Items share one
    /// type, and integers and floats count as one. A switched-off item of
    /// another type is a warning at that item.
    pub(super) fn check(
        &mut self,
        kind: Type,
        span: Span,
        place: Place,
        warnings: &mut Vec<Error>,
    ) -> Result<(), Error> {
        match self.live {
            Some((first, first_span)) if !first.mixes_with(kind) => {
                place.report(mixed(first, first_span, kind, span), warnings)
            }
            Some(_) => Ok(()),
            None if place.off => {
                self.early_off.push((kind, span));
                Ok(())
            }
            None => {
                self.live = Some((kind, span));
                for (off_kind, off_span) in self.early_off.drain(..) {
                    if !kind.mixes_with(off_kind) {
                        warnings.push(mixed(kind, span, off_kind, off_span).as_warning());
                    }
                }
                Ok(())
            }
        }
    }
}

pub(crate) fn mixed(first: Type, first_span: Span, kind: Type, span: Span) -> Error {
    Error::new(
        Code::MixedList,
        format!("list holds {} and {}", first.plural(), kind.plural()),
        Label::new(span).with_text(format!("{} here", kind.singular())),
    )
    .with_related(Label::new(first_span).with_text(format!("{} first", first.singular())))
    .with_hint("items in a list share one type, though choices and blocks may mix")
}

/// The type of a list item, for the one-type rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Type {
    String,
    /// Integers and floats, which may be mixed.
    Number,
    Boolean,
    Choice,
    Duration,
    Size,
    Percent,
    Color,
    List,
    Block,
}

impl Type {
    pub(crate) fn of(value: &Value) -> Self {
        match value {
            Value::String(_) => Type::String,
            Value::Integer(_) | Value::Float(_) => Type::Number,
            Value::Boolean(_) => Type::Boolean,
            Value::Choice(_) => Type::Choice,
            Value::Duration(_) => Type::Duration,
            Value::Size(_) => Type::Size,
            Value::Percent(_) => Type::Percent,
            Value::Color(_) => Type::Color,
        }
    }

    /// Whether items of these types may share a list. Choices and blocks
    /// mix, so a list can hold actions like `[lock, { spawn "foot" }]`.
    pub(crate) fn mixes_with(self, other: Type) -> bool {
        self == other
            || matches!(
                (self, other),
                (Type::Choice, Type::Block) | (Type::Block, Type::Choice)
            )
    }

    fn singular(self) -> &'static str {
        match self {
            Type::String => "a string",
            Type::Number => "a number",
            Type::Boolean => "a boolean",
            Type::Choice => "a choice",
            Type::Duration => "a duration",
            Type::Size => "a size",
            Type::Percent => "a percent",
            Type::Color => "a color",
            Type::List => "a list",
            Type::Block => "a block",
        }
    }

    fn plural(self) -> &'static str {
        match self {
            Type::String => "strings",
            Type::Number => "numbers",
            Type::Boolean => "booleans",
            Type::Choice => "choices",
            Type::Duration => "durations",
            Type::Size => "sizes",
            Type::Percent => "percents",
            Type::Color => "colors",
            Type::List => "lists",
            Type::Block => "blocks",
        }
    }
}
