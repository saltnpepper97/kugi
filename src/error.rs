//! Errors with fixed codes and locations.
//!
//! The code and the line are part of the language: every implementation
//! reports the same ones. Messages are plain wording and may improve.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::source::{Sources, Span};

/// What went wrong, named as the spec names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Code {
    /// The file is not valid UTF-8 or contains a lone CR.
    Encoding,
    /// The text doesn't match the grammar.
    Syntax,
    /// A string has an unknown or invalid escape.
    BadEscape,
    /// A number has an unknown unit, or duration units repeat or are out
    /// of order.
    BadUnit,
    /// A number doesn't fit in a signed 64-bit integer.
    OutOfRange,
    /// A key or label repeats in one block of one file.
    DuplicateKey,
    /// A key is both labeled and unlabeled in one block.
    MixedLabels,
    /// A list holds more than one type.
    MixedList,
    /// `+` is used with, or on top of, something that isn't a list.
    AppendNotList,
    /// A later file changes a block to a plain value, the reverse, or its
    /// labeling.
    ShapeChange,
    /// The version line is missing, not first, repeated or unsupported.
    BadVersion,
    /// A `::` line names no known directive.
    UnknownDirective,
    /// A required include doesn't exist, can't be read or needs a home
    /// folder the app didn't pass.
    IncludeMissing,
    /// A file includes itself, directly or through others.
    IncludeCycle,
    /// A file is loaded a second time without a cycle.
    IncludeTwice,
    /// An include points outside the folders the app allows.
    IncludeDenied,
    /// A limit is exceeded.
    Limit,
    /// A value doesn't fit what the app reads it into. This and the codes
    /// below come from reading a config into an app's types, not from
    /// the language.
    BadValue,
    /// A setting the app needs is not set.
    MissingKey,
    /// A setting the app doesn't know, when the app refuses those.
    UnknownKey,
}

impl Code {
    /// The code's fixed name, such as `duplicate-key`.
    pub fn name(self) -> &'static str {
        match self {
            Code::Encoding => "encoding",
            Code::Syntax => "syntax",
            Code::BadEscape => "bad-escape",
            Code::BadUnit => "bad-unit",
            Code::OutOfRange => "out-of-range",
            Code::DuplicateKey => "duplicate-key",
            Code::MixedLabels => "mixed-labels",
            Code::MixedList => "mixed-list",
            Code::AppendNotList => "append-not-list",
            Code::ShapeChange => "shape-change",
            Code::BadVersion => "bad-version",
            Code::UnknownDirective => "unknown-directive",
            Code::IncludeMissing => "include-missing",
            Code::IncludeCycle => "include-cycle",
            Code::IncludeTwice => "include-twice",
            Code::IncludeDenied => "include-denied",
            Code::Limit => "limit",
            Code::BadValue => "bad-value",
            Code::MissingKey => "missing-key",
            Code::UnknownKey => "unknown-key",
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A place in the source, with an optional note about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    /// The text the label points at.
    pub span: Span,
    /// What the label says, if anything.
    pub text: Option<String>,
}

impl Label {
    /// A label at `span` with no text.
    pub fn new(span: Span) -> Self {
        Self { span, text: None }
    }

    /// Gives the label text.
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }
}

/// Whether a problem stops a file from loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    /// A problem that stops the load.
    Error,
    /// Reported, but the file still loads. Problems inside switched-off
    /// config are warnings.
    Warning,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        })
    }
}

/// A problem in a file, with its fixed code and where it is.
///
/// The details live behind one box, so a `Result` that holds an error
/// is no bigger than its value, and an error is read through methods so
/// it can grow without breaking apps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(Box<Details>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Details {
    severity: Severity,
    code: Code,
    message: String,
    primary: Label,
    related: Vec<Label>,
    hint: Option<String>,
}

impl Error {
    /// An error with no related labels or hint.
    pub fn new(code: Code, message: impl Into<String>, primary: Label) -> Self {
        Self(Box::new(Details {
            severity: Severity::Error,
            code,
            message: message.into(),
            primary,
            related: Vec::new(),
            hint: None,
        }))
    }

    /// Adds a label for a related place, such as an earlier definition.
    pub fn with_related(mut self, label: Label) -> Self {
        self.0.related.push(label);
        self
    }

    /// Adds a hint that says how to fix the problem.
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.0.hint = Some(hint.into());
        self
    }

    /// The same problem, reported as a warning.
    pub fn as_warning(mut self) -> Self {
        self.0.severity = Severity::Warning;
        self
    }

    /// Whether the problem stops the load.
    pub fn severity(&self) -> Severity {
        self.0.severity
    }

    /// The fixed code.
    pub fn code(&self) -> Code {
        self.0.code
    }

    /// One plain sentence: lowercase, no full stop.
    pub fn message(&self) -> &str {
        &self.0.message
    }

    /// Where the problem is.
    pub fn primary(&self) -> &Label {
        &self.0.primary
    }

    /// Other places that explain it, such as a first definition.
    pub fn related(&self) -> &[Label] {
        &self.0.related
    }

    /// One fix worth suggesting, if there is one.
    pub fn hint(&self) -> Option<&str> {
        self.0.hint.as_deref()
    }

    /// The one-line form, `file:line:column: error[code]: message`, or
    /// `warning[code]` for a warning.
    pub fn line<'a>(&'a self, sources: &'a Sources) -> impl fmt::Display + 'a {
        OneLine {
            error: self,
            sources,
        }
    }
}

struct OneLine<'a> {
    error: &'a Error,
    sources: &'a Sources,
}

impl fmt::Display for OneLine<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let span = self.error.primary().span;
        let at = self.sources.position(span);
        write!(
            f,
            "{}:{}:{}: {}[{}]: {}",
            self.sources.name(span.file),
            at.line,
            at.column,
            self.error.severity(),
            self.error.code(),
            self.error.message(),
        )
    }
}
