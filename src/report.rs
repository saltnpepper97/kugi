//! Drawing an error as a full report with the source lines it points at.
//!
//! ```text
//! error[duplicate-key]: dpms is defined twice
//!   --> stasis.kugi:31:1
//!    |
//! 22 | dpms {
//!    | ---- first defined here
//! ...
//! 31 | dpms {
//!    | ^^^^ defined again here
//!    |
//!    = hint: merge them, or switch one off with --
//! ```

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use crate::error::{Error, Label, Severity};
use crate::source::{FileId, Sources};

/// How a report is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// Plain text, for logs and files.
    #[default]
    Plain,
    /// Colored with ANSI escapes, for terminals.
    Ansi,
}

/// Tabs are drawn as this many spaces, so markers line up under them.
const TAB_WIDTH: usize = 4;

impl Error {
    /// The full report: the message, each line it points at with markers
    /// under the spans, and the hint. `^` marks the main place and `-` the
    /// related ones. Ends with a newline.
    pub fn report(&self, sources: &Sources, style: Style) -> String {
        let paint = Paint { style };
        let mut out = String::new();
        let (severity_color, primary_color) = match self.severity() {
            Severity::Error => (RED, RED),
            Severity::Warning => (YELLOW, YELLOW),
        };
        let _ = writeln!(
            out,
            "{}{}",
            paint.wrap(
                &format!("{}[{}]", self.severity(), self.code()),
                severity_color
            ),
            paint.wrap(&format!(": {}", self.message()), BOLD),
        );

        // Labels by file, the main file first, then files as related labels
        // first name them.
        let mut labels: Vec<(&Label, bool)> = Vec::with_capacity(1 + self.related().len());
        labels.push((self.primary(), true));
        labels.extend(self.related().iter().map(|label| (label, false)));
        let mut files: Vec<FileId> = Vec::new();
        for (label, _) in &labels {
            if !files.contains(&label.span.file) {
                files.push(label.span.file);
            }
        }

        let width = labels
            .iter()
            .map(|(label, _)| digits(sources.position(label.span).line))
            .max()
            .unwrap_or(1);
        let gutter = |out: &mut String, number: Option<usize>| {
            let number = number.map_or(String::new(), |number| format!("{number}"));
            let _ = write!(out, "{}", paint.wrap(&format!("{number:>width$} |"), BLUE));
        };

        for (index, &file) in files.iter().enumerate() {
            let mut here: Vec<&(&Label, bool)> = labels
                .iter()
                .filter(|(label, _)| label.span.file == file)
                .collect();
            here.sort_by_key(|(label, _)| label.span.start);
            let first = if index == 0 {
                self.primary().span
            } else {
                here[0].0.span
            };
            let at = sources.position(first);
            let arrow = if index == 0 { "-->" } else { ":::" };
            let _ = writeln!(
                out,
                "{:width$}{} {}:{}:{}",
                "",
                paint.wrap(arrow, BLUE),
                sources.name(file),
                at.line,
                at.column,
            );
            let text = sources.text(file);
            if text.is_empty() {
                continue;
            }
            gutter(&mut out, None);
            out.push('\n');

            let mut last_line = None;
            for &&(label, primary) in &here {
                let line = sources.position(label.span).line;
                let line_start = text[..label.span.start]
                    .rfind('\n')
                    .map_or(0, |newline| newline + 1);
                let line_end = text[line_start..]
                    .find('\n')
                    .map_or(text.len(), |newline| line_start + newline);
                if last_line != Some(line) {
                    if last_line.is_some_and(|last| line > last + 1) {
                        let _ = writeln!(out, "{}", paint.wrap("...", BLUE));
                    }
                    gutter(&mut out, Some(line));
                    let source = expand_tabs(&text[line_start..line_end]);
                    if !source.is_empty() {
                        out.push(' ');
                        out.push_str(source.trim_end());
                    }
                    out.push('\n');
                    last_line = Some(line);
                }

                // A span past the end of its line is marked to the line's end.
                let end = label.span.end.min(line_end);
                let before = display_width(&text[line_start..label.span.start]);
                let length = display_width(&text[label.span.start..end]).max(1);
                let (mark, color) = if primary {
                    ('^', primary_color)
                } else {
                    ('-', BLUE)
                };
                let mut markers: String = core::iter::repeat_n(mark, length).collect();
                if let Some(label_text) = &label.text {
                    markers.push(' ');
                    markers.push_str(label_text);
                }
                gutter(&mut out, None);
                let _ = writeln!(out, " {:before$}{}", "", paint.wrap(&markers, color));
            }
        }

        if let Some(hint) = &self.hint() {
            gutter(&mut out, None);
            out.push('\n');
            let _ = writeln!(out, "{:width$} {} {hint}", "", paint.wrap("= hint:", BOLD));
        }
        out
    }
}

struct Paint {
    style: Style,
}

const RED: &str = "\x1b[1;31m";
const YELLOW: &str = "\x1b[1;33m";
const BLUE: &str = "\x1b[1;34m";
const BOLD: &str = "\x1b[1m";
const RESET: &str = "\x1b[0m";

impl Paint {
    fn wrap(&self, text: &str, color: &str) -> String {
        match self.style {
            Style::Plain => String::from(text),
            Style::Ansi => format!("{color}{text}{RESET}"),
        }
    }
}

fn digits(number: usize) -> usize {
    let mut digits = 1;
    let mut rest = number / 10;
    while rest > 0 {
        digits += 1;
        rest /= 10;
    }
    digits
}

fn expand_tabs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        match c {
            '\t' => out.extend(core::iter::repeat_n(' ', TAB_WIDTH)),
            c => out.push(c),
        }
    }
    out
}

/// How many terminal columns `text` takes.
fn display_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// Wide characters, such as CJK and most emoji, take two columns, and
/// combining marks none. Close enough for markers to line up in practice.
fn char_width(c: char) -> usize {
    match c {
        '\t' => TAB_WIDTH,
        '\u{0300}'..='\u{036F}' | '\u{200B}'..='\u{200F}' | '\u{FE00}'..='\u{FE0F}' => 0,
        '\u{1100}'..='\u{115F}'
        | '\u{2E80}'..='\u{A4CF}'
        | '\u{AC00}'..='\u{D7A3}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FE30}'..='\u{FE4F}'
        | '\u{FF00}'..='\u{FF60}'
        | '\u{FFE0}'..='\u{FFE6}'
        | '\u{1F300}'..='\u{1F64F}'
        | '\u{1F900}'..='\u{1F9FF}'
        | '\u{20000}'..='\u{3FFFD}' => 2,
        _ => 1,
    }
}
