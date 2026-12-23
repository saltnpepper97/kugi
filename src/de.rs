//! Reading a config into the app's own types with serde.
//!
//! Reading is strict, because types never change silently: a duration
//! reads only into `Duration`, a color only into [`Color`], and text only
//! from a quoted string or a choice. Integers fit float fields, as they
//! may mix in lists. Choices read into enums, and a block with one key
//! reads into the enum variant that key names. Any other value reads into
//! the variant named after its type, so `enum Fill { Auto, Color(Color) }`
//! takes either `auto` or `#88c0d0`. An integer may read into a `Float`
//! variant.
//!
//! Blocks and labeled entries read into maps, or into `Vec<(String, T)>`
//! to keep the order they were written in without another crate.
//! `#[serde(flatten)]` doesn't work with Kugi's own types, such as
//! durations, because serde reads flattened values without them.
//!
//! Keys are never converted between cases, so apps write
//! `#[serde(rename_all = "kebab-case")]` to read `lock-screen` into
//! `lock_screen`.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use serde::de::{
    self, DeserializeOwned, DeserializeSeed, EnumAccess, IntoDeserializer, MapAccess, SeqAccess,
    VariantAccess, Visitor,
};

use crate::config::{Data, Item, Table};
use crate::error::{Code, Error, Label};
#[cfg(feature = "std")]
use crate::load::Options;
use crate::load::{LoadError, Loaded};
use crate::source::{FileId, Span};
use crate::value::{Color, Value};

impl Loaded {
    /// Reads the config into `T`. A value that doesn't fit is reported
    /// at the line that set it.
    pub fn deserialize<T: DeserializeOwned>(&self) -> Result<T, LoadError> {
        let root = Item {
            data: Data::Block(self.config.settings.clone()),
            origin: Span::new(FileId::FIRST, 0, 0),
        };
        T::deserialize(Reader {
            item: &root,
            path: String::new(),
        })
        .map_err(|problem| LoadError {
            error: problem.into_error(root.origin),
            sources: self.sources.clone(),
        })
    }
}

/// Loads a file and its includes from the file system and reads the
/// config into `T`, as [`load_file`](crate::load_file) and
/// [`Loaded::deserialize`] do.
///
/// ```no_run
/// use std::time::Duration;
///
/// #[derive(serde::Deserialize)]
/// #[serde(rename_all = "kebab-case")]
/// struct Settings {
///     debounce: Duration,
///     monitor_media: bool,
/// }
///
/// let settings: Settings = match kugi::from_file("/etc/stasis/stasis.kugi") {
///     Ok(settings) => settings,
///     // Prints the full report, pointing at the line that doesn't fit.
///     Err(failed) => return eprintln!("{failed}"),
/// };
/// ```
#[cfg(feature = "std")]
pub fn from_file<T: DeserializeOwned>(path: &str) -> Result<T, LoadError> {
    crate::load::load_file(path)?.deserialize()
}

/// Reads a file into `T`, as [`from_file`] does, with the app's own
/// options, such as its repeatable keys.
///
/// ```no_run
/// #[derive(serde::Deserialize)]
/// struct Autostart {
///     once: Vec<String>,
/// }
///
/// #[derive(serde::Deserialize)]
/// struct Settings {
///     autostart: Autostart,
/// }
///
/// let options = kugi::Options {
///     repeatable: kugi::Repeatable::new(["autostart.once"]),
///     ..kugi::Options::from_env()
/// };
/// let settings: Settings = kugi::from_file_with("/etc/rook/rook.kugi", &options)?;
/// # Ok::<(), kugi::LoadError>(())
/// ```
#[cfg(feature = "std")]
pub fn from_file_with<T: DeserializeOwned>(path: &str, options: &Options) -> Result<T, LoadError> {
    crate::load::load_file_with(path, options)?.deserialize()
}

/// A problem met while reading. Serde raises some before the reader
/// knows which setting they are about, so the message may still need its
/// setting's path, and its place in the file.
#[derive(Debug)]
pub(crate) struct Problem {
    code: Code,
    subject: Subject,
    message: String,
    hint: Option<String>,
    at: Option<Span>,
}

#[derive(Debug)]
enum Subject {
    /// The message is complete.
    Named,
    /// The message follows the path of the setting being read.
    Itself,
    /// The message follows the path of a setting inside it, such as a
    /// missing field.
    Inside(&'static str),
}

impl Problem {
    fn new(code: Code, message: String) -> Problem {
        Problem {
            code,
            subject: Subject::Named,
            message,
            hint: None,
            at: None,
        }
    }

    /// A message that follows the setting's path, like " can't be x".
    fn about(code: Code, subject: Subject, message: String) -> Problem {
        Problem {
            subject,
            ..Problem::new(code, message)
        }
    }

    fn hint(mut self, hint: String) -> Problem {
        self.hint = Some(hint);
        self
    }

    /// Places a problem that doesn't know where it is yet.
    fn at(mut self, span: Span) -> Problem {
        self.at.get_or_insert(span);
        self
    }

    fn into_error(self, fallback: Span) -> Error {
        let error = Error::new(
            self.code,
            self.message,
            Label::new(self.at.unwrap_or(fallback)),
        );
        match self.hint {
            Some(hint) => error.with_hint(hint),
            None => error,
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.subject {
            Subject::Named | Subject::Itself => f.write_str(&self.message),
            Subject::Inside(field) => write!(f, "{field}{}", self.message),
        }
    }
}

impl core::error::Error for Problem {}

/// Problems serde itself raises, such as a missing field. The reader that
/// sees one fills in the setting it is about.
impl de::Error for Problem {
    fn custom<T: fmt::Display>(message: T) -> Problem {
        Problem::about(Code::BadValue, Subject::Itself, format!(": {message}"))
    }

    fn invalid_type(unexpected: de::Unexpected<'_>, expected: &dyn de::Expected) -> Problem {
        let expected = format!("{expected}");
        let problem = Problem::about(
            Code::BadValue,
            Subject::Itself,
            format!(" must be {expected}, but it is {unexpected}"),
        );
        // Serde asks for a duration or color this way only when it has
        // already read the value without its Kugi type, as flatten does.
        match expected.as_str() {
            "struct Duration" | "struct Color" => problem.hint(String::from(
                "#[serde(flatten)] reads values without their Kugi types, so give this block a field of its own",
            )),
            _ => problem,
        }
    }

    fn invalid_value(unexpected: de::Unexpected<'_>, expected: &dyn de::Expected) -> Problem {
        Problem::invalid_type(unexpected, expected)
    }

    fn invalid_length(length: usize, expected: &dyn de::Expected) -> Problem {
        Problem::about(
            Code::BadValue,
            Subject::Itself,
            format!(" holds {length} items, but the app expects {expected}"),
        )
    }

    fn unknown_variant(variant: &str, expected: &'static [&'static str]) -> Problem {
        Problem::about(
            Code::BadValue,
            Subject::Itself,
            format!(" can't be {variant}"),
        )
        .hint(format!("it can be {}", list(expected)))
    }

    fn unknown_field(_field: &str, expected: &'static [&'static str]) -> Problem {
        let problem = Problem::about(
            Code::UnknownKey,
            Subject::Itself,
            String::from(" is not a setting the app knows"),
        );
        match expected {
            [] => problem,
            _ => problem.hint(format!("the settings here are {}", list(expected))),
        }
    }

    fn missing_field(field: &'static str) -> Problem {
        Problem::about(
            Code::MissingKey,
            Subject::Inside(field),
            String::from(" is not set"),
        )
        .hint(String::from("the app needs this setting"))
    }
}

/// Reads one item. `path` names it in messages.
struct Reader<'a> {
    item: &'a Item,
    path: String,
}

impl<'a> Reader<'a> {
    fn child(&self, item: &'a Item, part: &str) -> Reader<'a> {
        let path = match self.path.as_str() {
            "" => part.to_owned(),
            parent => format!("{parent}.{part}"),
        };
        Reader { item, path }
    }

    /// The path in a message, or "the config" for the whole file.
    fn name(&self) -> &str {
        if self.path.is_empty() {
            "the config"
        } else {
            &self.path
        }
    }

    fn wrong(&self, expected: &str) -> Problem {
        let problem = Problem::new(
            Code::BadValue,
            format!(
                "{} must be {expected}, but it is {}",
                self.name(),
                kind(&self.item.data)
            ),
        )
        .at(self.item.origin);
        match &self.item.data {
            Data::Value(Value::String(text)) if expected.starts_with("one of") => {
                problem.hint(format!("write {text} without quotes, since it is a choice"))
            }
            Data::Value(Value::String(_)) if expected != "one character in quotes" => problem.hint(
                String::from("anything in quotes is text, so write it without them"),
            ),
            Data::Value(Value::Duration(_)) => {
                problem.hint(String::from("read durations into std::time::Duration"))
            }
            Data::Value(Value::Color(_)) => {
                problem.hint(String::from("read colors into kugi::Color"))
            }
            _ => problem,
        }
    }

    /// An enum with no variant for this value's type. Text keeps the hint
    /// about quotes, since it was most likely meant as a choice.
    fn no_variant(&self, expected: &str, data: &Data) -> Problem {
        let problem = self.wrong(expected);
        match (data, type_names(data).first()) {
            (Data::Value(Value::String(_)), _) | (_, None) => problem,
            (_, Some(kind)) => {
                let mut name = String::from(*kind);
                name[..1].make_ascii_uppercase();
                problem.hint(format!(
                    "an enum takes a {kind} through a variant named {name}"
                ))
            }
        }
    }

    /// Fills in the setting a problem from serde is about, and where it
    /// is, unless a reader further in already did.
    fn place(&self, problem: Problem) -> Problem {
        let message = match problem.subject {
            Subject::Named => problem.message,
            Subject::Itself => format!("{}{}", self.name(), problem.message),
            Subject::Inside(field) => {
                format!("{}{}", self.child(self.item, field).path, problem.message)
            }
        };
        Problem {
            subject: Subject::Named,
            message,
            ..problem
        }
        .at(self.item.origin)
    }

    fn integer(&self, expected: &str) -> Result<i128, Problem> {
        match &self.item.data {
            Data::Value(Value::Integer(number)) => Ok(i128::from(*number)),
            Data::Value(Value::Size(bytes)) => Ok(i128::from(*bytes)),
            _ => Err(self.wrong(expected)),
        }
    }

    fn fitting<T: TryFrom<i128>>(&self, name: &str) -> Result<T, Problem> {
        let number = self.integer("an integer")?;
        T::try_from(number).map_err(|_| {
            Problem::new(
                Code::OutOfRange,
                format!("{} is {number}, which doesn't fit in {name}", self.name()),
            )
            .at(self.item.origin)
        })
    }

    fn float(&self) -> Result<f64, Problem> {
        match &self.item.data {
            Data::Value(Value::Float(number) | Value::Percent(number)) => Ok(*number),
            // Integers may stand for floats, as they may mix in lists.
            Data::Value(Value::Integer(number)) => Ok(*number as f64),
            _ => Err(self.wrong("a number")),
        }
    }

    fn table(&self) -> Option<&'a Table> {
        match &self.item.data {
            Data::Block(table) | Data::Labeled(table) => Some(table),
            _ => None,
        }
    }
}

macro_rules! integers {
    ($($method:ident $visit:ident $type:ty),*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
            let number: $type = self.fitting(stringify!($type))?;
            visitor.$visit(number).map_err(|problem| self.place(problem))
        }
    )*};
}

impl<'de> de::Deserializer<'de> for Reader<'_> {
    type Error = Problem;

    /// For types that take anything, the value reads as its JSON form.
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        let result = match &self.item.data {
            Data::Value(value) => match value {
                Value::String(text) | Value::Choice(text) => visitor.visit_str(text),
                Value::Integer(number) => visitor.visit_i64(*number),
                Value::Float(number) | Value::Percent(number) => visitor.visit_f64(*number),
                Value::Boolean(flag) => visitor.visit_bool(*flag),
                Value::Duration(number) | Value::Size(number) => visitor.visit_u64(*number),
                Value::Color(color) => visitor.visit_string(format!(
                    "#{:02x}{:02x}{:02x}{:02x}",
                    color.red, color.green, color.blue, color.alpha
                )),
            },
            Data::List(_) => return self.deserialize_seq(visitor),
            Data::Block(_) | Data::Labeled(_) => return self.deserialize_map(visitor),
        };
        result.map_err(|problem| self.place(problem))
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        match &self.item.data {
            Data::Value(Value::Boolean(flag)) => visitor
                .visit_bool(*flag)
                .map_err(|problem| self.place(problem)),
            _ => Err(self.wrong("true or false")),
        }
    }

    integers!(
        deserialize_i8 visit_i8 i8, deserialize_i16 visit_i16 i16, deserialize_i32 visit_i32 i32,
        deserialize_i64 visit_i64 i64, deserialize_i128 visit_i128 i128,
        deserialize_u8 visit_u8 u8, deserialize_u16 visit_u16 u16, deserialize_u32 visit_u32 u32,
        deserialize_u64 visit_u64 u64, deserialize_u128 visit_u128 u128
    );

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        // An f32 field takes the nearest f32.
        let number = self.float()? as f32;
        visitor
            .visit_f32(number)
            .map_err(|problem| self.place(problem))
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        let number = self.float()?;
        visitor
            .visit_f64(number)
            .map_err(|problem| self.place(problem))
    }

    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        match &self.item.data {
            Data::Value(Value::String(text)) if text.chars().count() == 1 => visitor
                .visit_str(text)
                .map_err(|problem| self.place(problem)),
            _ => Err(self.wrong("one character in quotes")),
        }
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        match &self.item.data {
            Data::Value(Value::String(text) | Value::Choice(text)) => visitor
                .visit_str(text)
                .map_err(|problem| self.place(problem)),
            _ => Err(self.wrong("text")),
        }
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        self.deserialize_str(visitor)
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Problem> {
        Err(self.wrong("bytes, which Kugi doesn't have"))
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        self.deserialize_bytes(visitor)
    }

    /// A setting that is there is never none: absent settings are none.
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        visitor.visit_some(self)
    }

    fn deserialize_unit<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Problem> {
        Err(self.wrong("nothing, which Kugi doesn't have"))
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Problem> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Problem> {
        visitor.visit_newtype_struct(self)
    }

    /// A list reads item by item. A block or labeled entries read as
    /// name and value pairs, in the order they were written.
    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        let result = match &self.item.data {
            Data::List(items) => visitor.visit_seq(Items {
                reader: &self,
                items: items.iter().enumerate(),
            }),
            Data::Block(table) | Data::Labeled(table) => visitor.visit_seq(Pairs {
                reader: &self,
                entries: table.iter(),
            }),
            _ => return Err(self.wrong("a list")),
        };
        result.map_err(|problem| self.place(problem))
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _length: usize,
        visitor: V,
    ) -> Result<V::Value, Problem> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _length: usize,
        visitor: V,
    ) -> Result<V::Value, Problem> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        let Some(table) = self.table() else {
            return Err(self.wrong("a block"));
        };
        let entries = Entries {
            reader: &self,
            entries: table.iter(),
            value: None,
        };
        visitor
            .visit_map(entries)
            .map_err(|problem| self.place(problem))
    }

    /// Durations and colors read as structs, the way serde asks for them.
    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Problem> {
        match (name, fields, &self.item.data) {
            ("Duration", ["secs", "nanos"], Data::Value(Value::Duration(ms))) => {
                visitor.visit_map(Numbers::new(&[
                    ("secs", ms / 1000),
                    ("nanos", ms % 1000 * 1_000_000),
                ]))
            }
            ("Duration", ["secs", "nanos"], _) => Err(self.wrong("a duration, like 5m")),
            ("Color", COLOR_FIELDS, Data::Value(Value::Color(color))) => {
                let part = u64::from;
                visitor.visit_map(Numbers::new(&[
                    ("red", part(color.red)),
                    ("green", part(color.green)),
                    ("blue", part(color.blue)),
                    ("alpha", part(color.alpha)),
                ]))
            }
            ("Color", COLOR_FIELDS, _) => Err(self.wrong("a color, like #88c0d0")),
            (_, _, Data::Block(_)) => return self.deserialize_map(visitor),
            _ => Err(self.wrong("a block")),
        }
        .map_err(|problem| self.place(problem))
    }

    /// A choice names a variant with no value. A block with one key names
    /// the variant and holds its value.
    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Problem> {
        let expected = format!("one of {}", list(variants));
        let choice = match &self.item.data {
            Data::Value(Value::Choice(choice)) => Variant::Choice(choice),
            Data::Block(table) if table.len() == 1 => {
                let (key, item) = table.iter().next().expect("the block has one key");
                Variant::Block(key, self.child(item, key))
            }
            data => {
                let named = type_names(data).iter().find_map(|kind| {
                    variants
                        .iter()
                        .find(|variant| variant.eq_ignore_ascii_case(kind))
                });
                match named {
                    Some(variant) => Variant::Typed(
                        variant,
                        Reader {
                            item: self.item,
                            path: self.path.clone(),
                        },
                    ),
                    None => return Err(self.no_variant(&expected, data)),
                }
            }
        };
        visitor
            .visit_enum(Enum {
                reader: &self,
                choice,
            })
            .map_err(|problem| self.place(problem))
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        self.deserialize_str(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        visitor.visit_unit()
    }
}

const COLOR_FIELDS: &[&str] = &["red", "green", "blue", "alpha"];

struct Items<'r, 'a, I> {
    reader: &'r Reader<'a>,
    items: I,
}

impl<'de, 'a, I: Iterator<Item = (usize, &'a Item)>> SeqAccess<'de> for Items<'_, 'a, I> {
    type Error = Problem;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Problem> {
        let Some((index, item)) = self.items.next() else {
            return Ok(None);
        };
        let reader = Reader {
            item,
            path: format!("{} item {}", self.reader.name(), index + 1),
        };
        let place = Reader {
            item,
            path: reader.path.clone(),
        };
        seed.deserialize(reader)
            .map(Some)
            .map_err(|problem| place.place(problem))
    }
}

/// A block's entries, read as name and value pairs.
struct Pairs<'r, 'a, I> {
    reader: &'r Reader<'a>,
    entries: I,
}

impl<'de, 'a, I: Iterator<Item = (&'a str, &'a Item)>> SeqAccess<'de> for Pairs<'_, 'a, I> {
    type Error = Problem;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Problem> {
        let Some((name, item)) = self.entries.next() else {
            return Ok(None);
        };
        let shown = if self.reader.item.data_is_labeled() {
            label(name)
        } else {
            name.to_owned()
        };
        let pair = Pair {
            block: self.reader,
            name: Some(name),
            value: Some(self.reader.child(item, &shown)),
        };
        seed.deserialize(pair).map(Some)
    }
}

/// One name and its value, which read only as a pair, like
/// `(String, Step)`.
struct Pair<'r, 'a> {
    block: &'r Reader<'a>,
    /// The name until it has been read.
    name: Option<&'a str>,
    /// The value until it has been read.
    value: Option<Reader<'a>>,
}

impl<'de> de::Deserializer<'de> for Pair<'_, '_> {
    type Error = Problem;

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Problem> {
        Err(Problem::new(
            Code::BadValue,
            format!(
                "{} is {}, so read it into a map or a list of pairs, like Vec<(String, T)>",
                self.block.name(),
                kind(&self.block.item.data)
            ),
        )
        .at(self.block.item.origin))
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _length: usize,
        visitor: V,
    ) -> Result<V::Value, Problem> {
        visitor.visit_seq(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Problem> {
        visitor.visit_seq(self)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _length: usize,
        visitor: V,
    ) -> Result<V::Value, Problem> {
        visitor.visit_seq(self)
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct map struct enum identifier ignored_any
    }
}

/// The name, then the value.
impl<'de> SeqAccess<'de> for Pair<'_, '_> {
    type Error = Problem;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Problem> {
        if let Some(name) = self.name.take() {
            return seed.deserialize(name.into_deserializer()).map(Some);
        }
        let Some(value) = self.value.take() else {
            return Ok(None);
        };
        let place = Reader {
            item: value.item,
            path: value.path.clone(),
        };
        seed.deserialize(value)
            .map(Some)
            .map_err(|problem| place.place(problem))
    }
}

struct Entries<'r, 'a, I> {
    reader: &'r Reader<'a>,
    entries: I,
    value: Option<Reader<'a>>,
}

impl<'de, 'a, I: Iterator<Item = (&'a str, &'a Item)>> MapAccess<'de> for Entries<'_, 'a, I> {
    type Error = Problem;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Problem> {
        let Some((key, item)) = self.entries.next() else {
            return Ok(None);
        };
        let shown = if self.reader.item.data_is_labeled() {
            label(key)
        } else {
            key.to_owned()
        };
        let reader = self.reader.child(item, &shown);
        let key = seed
            .deserialize(key.into_deserializer())
            .map_err(|problem| reader.place(problem))?;
        self.value = Some(reader);
        Ok(Some(key))
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, Problem> {
        let reader = self
            .value
            .take()
            .expect("serde reads a key before its value");
        let place = Reader {
            item: reader.item,
            path: reader.path.clone(),
        };
        seed.deserialize(reader)
            .map_err(|problem| place.place(problem))
    }
}

impl Item {
    fn data_is_labeled(&self) -> bool {
        matches!(self.data, Data::Labeled(_))
    }
}

/// The parts of a duration or color, read as a struct.
struct Numbers {
    fields: Vec<(&'static str, u64)>,
    at: usize,
}

impl Numbers {
    fn new(fields: &[(&'static str, u64)]) -> Numbers {
        Numbers {
            fields: fields.to_vec(),
            at: 0,
        }
    }
}

impl<'de> MapAccess<'de> for Numbers {
    type Error = Problem;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Problem> {
        match self.fields.get(self.at) {
            Some(&(name, _)) => seed.deserialize(name.into_deserializer()).map(Some),
            None => Ok(None),
        }
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, Problem> {
        let (_, number) = self.fields[self.at];
        self.at += 1;
        seed.deserialize(number.into_deserializer())
    }
}

enum Variant<'a> {
    Choice(&'a str),
    Block(&'a str, Reader<'a>),
    /// A value read into the variant named after its type.
    Typed(&'static str, Reader<'a>),
}

/// The variant names a value's type answers to, best first.
fn type_names(data: &Data) -> &'static [&'static str] {
    match data {
        Data::Value(Value::String(_)) => &["string"],
        Data::Value(Value::Integer(_)) => &["integer", "float"],
        Data::Value(Value::Float(_)) => &["float"],
        Data::Value(Value::Boolean(_)) => &["boolean"],
        Data::Value(Value::Duration(_)) => &["duration"],
        Data::Value(Value::Size(_)) => &["size"],
        Data::Value(Value::Percent(_)) => &["percent"],
        Data::Value(Value::Color(_)) => &["color"],
        Data::List(_) => &["list"],
        Data::Block(_) => &["block"],
        Data::Value(Value::Choice(_)) | Data::Labeled(_) => &[],
    }
}

struct Enum<'r, 'a> {
    reader: &'r Reader<'a>,
    choice: Variant<'a>,
}

impl<'de, 'r, 'a> EnumAccess<'de> for Enum<'r, 'a> {
    type Error = Problem;
    type Variant = Enum<'r, 'a>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, Self::Variant), Problem> {
        let name = match &self.choice {
            Variant::Choice(name) | Variant::Block(name, _) => *name,
            Variant::Typed(name, _) => name,
        };
        let value = seed.deserialize(name.into_deserializer())?;
        Ok((value, self))
    }
}

impl<'de> VariantAccess<'de> for Enum<'_, '_> {
    type Error = Problem;

    fn unit_variant(self) -> Result<(), Problem> {
        match self.choice {
            Variant::Choice(_) => Ok(()),
            Variant::Block(name, _) => Err(self
                .reader
                .wrong(&format!("the choice {name}, with no block"))),
            Variant::Typed(name, _) => Err(self.reader.wrong(&format!("the choice {name}"))),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Problem> {
        match self.choice {
            Variant::Block(_, inner) | Variant::Typed(_, inner) => seed.deserialize(inner),
            Variant::Choice(name) => {
                Err(self.reader.wrong(&format!("a block like {{ {name} ... }}")))
            }
        }
    }

    fn tuple_variant<V: Visitor<'de>>(
        self,
        _length: usize,
        visitor: V,
    ) -> Result<V::Value, Problem> {
        match self.choice {
            Variant::Block(_, inner) | Variant::Typed(_, inner) => {
                de::Deserializer::deserialize_seq(inner, visitor)
            }
            Variant::Choice(name) => Err(self
                .reader
                .wrong(&format!("a block like {{ {name} [...] }}"))),
        }
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Problem> {
        match self.choice {
            Variant::Block(_, inner) | Variant::Typed(_, inner) => {
                de::Deserializer::deserialize_struct(inner, "", fields, visitor)
            }
            Variant::Choice(name) => Err(self
                .reader
                .wrong(&format!("a block like {{ {name} {{ ... }} }}"))),
        }
    }
}

/// What kind of value data is, for messages.
fn kind(data: &Data) -> &'static str {
    match data {
        Data::Value(Value::String(_)) => "text",
        Data::Value(Value::Choice(_)) => "a choice",
        Data::Value(Value::Integer(_)) => "an integer",
        Data::Value(Value::Float(_)) => "a float",
        Data::Value(Value::Boolean(_)) => "a boolean",
        Data::Value(Value::Duration(_)) => "a duration",
        Data::Value(Value::Size(_)) => "a size",
        Data::Value(Value::Percent(_)) => "a percent",
        Data::Value(Value::Color(_)) => "a color",
        Data::List(_) => "a list",
        Data::Block(_) => "a block",
        Data::Labeled(_) => "labeled entries",
    }
}

/// A label as a path writes it.
fn label(text: &str) -> String {
    let plain =
        !text.is_empty() && !text.contains(|c: char| c == '.' || c == '"' || c.is_whitespace());
    if plain {
        text.to_owned()
    } else {
        format!("{text:?}")
    }
}

fn list(names: &[&str]) -> String {
    match names {
        [] => String::from("nothing"),
        [only] => (*only).to_owned(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// Reads a color from a Kugi color only, never from text, so a quoted
/// `"#88c0d0"` is refused.
impl<'de> de::Deserialize<'de> for Color {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
        struct Parts;

        impl<'de> Visitor<'de> for Parts {
            type Value = Color;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a color")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Color, M::Error> {
                let mut parts = [0u8, 0, 0, 255];
                while let Some(name) = map.next_key::<String>()? {
                    let at = COLOR_FIELDS.iter().position(|field| *field == name);
                    let at = at.ok_or_else(|| de::Error::unknown_field(&name, COLOR_FIELDS))?;
                    parts[at] = map.next_value()?;
                }
                let [red, green, blue, alpha] = parts;
                Ok(Color {
                    red,
                    green,
                    blue,
                    alpha,
                })
            }
        }

        deserializer.deserialize_struct("Color", COLOR_FIELDS, Parts)
    }
}
