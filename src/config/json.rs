//! Writing the config as JSON, mapped the same way in every
//! implementation.

use alloc::format;
use alloc::string::String;
use core::fmt::Write;

use super::{Config, Data, Item, Table};
use crate::value::Value;

const INDENT: &str = "  ";

impl Config {
    /// The config as JSON, two spaces to a level. Durations are whole
    /// milliseconds, sizes whole bytes, percents fractions and colors
    /// lowercase `#rrggbbaa`. Blocks and labeled entries are objects, in
    /// the order their keys first appeared.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        table(&mut out, &self.settings, 0);
        out.push('\n');
        out
    }
}

impl Item {
    /// The item as JSON, in the same form as [`Config::to_json`].
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        item(&mut out, self, 0);
        out.push('\n');
        out
    }
}

fn table(out: &mut String, table: &Table, depth: usize) {
    if table.is_empty() {
        out.push_str("{}");
        return;
    }
    out.push('{');
    for (index, (key, item)) in table.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        line(out, depth + 1);
        string(out, key);
        out.push_str(": ");
        self::item(out, item, depth + 1);
    }
    line(out, depth);
    out.push('}');
}

fn item(out: &mut String, item: &Item, depth: usize) {
    match &item.data {
        Data::Value(value) => self::value(out, value),
        Data::Block(inner) | Data::Labeled(inner) => table(out, inner, depth),
        Data::List(items) if items.is_empty() => out.push_str("[]"),
        Data::List(items) => {
            out.push('[');
            for (index, element) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                line(out, depth + 1);
                self::item(out, element, depth + 1);
            }
            line(out, depth);
            out.push(']');
        }
    }
}

fn value(out: &mut String, value: &Value) {
    // Writing to a String can't fail.
    let _ = match value {
        Value::String(text) | Value::Choice(text) => {
            string(out, text);
            Ok(())
        }
        Value::Integer(number) => write!(out, "{number}"),
        // Debug is the shortest text that reads back as the same float,
        // with an exponent when that is shorter, and keeps -0.0.
        Value::Float(number) | Value::Percent(number) => write!(out, "{number:?}"),
        Value::Boolean(flag) => write!(out, "{flag}"),
        Value::Duration(ms) => write!(out, "{ms}"),
        Value::Size(bytes) => write!(out, "{bytes}"),
        Value::Color(color) => write!(
            out,
            "\"#{:02x}{:02x}{:02x}{:02x}\"",
            color.red, color.green, color.blue, color.alpha
        ),
    };
}

fn string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c < ' ' || c == '\u{7f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn line(out: &mut String, depth: usize) {
    out.push('\n');
    for _ in 0..depth {
        out.push_str(INDENT);
    }
}
