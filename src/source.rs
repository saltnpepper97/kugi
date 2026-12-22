//! Source files and locations within them.

use alloc::string::String;
use alloc::vec::Vec;

/// Identifies one file in a [`Sources`] list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileId(usize);

impl FileId {
    /// The first file added, which is a load's main file.
    #[cfg(feature = "serde")]
    pub(crate) const FIRST: FileId = FileId(0);
}

/// A byte range within one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// The file the span is in.
    pub file: FileId,
    /// The first byte.
    pub start: usize,
    /// The byte after the last one.
    pub end: usize,
}

impl Span {
    /// A span from byte `start` up to byte `end`.
    pub fn new(file: FileId, start: usize, end: usize) -> Self {
        debug_assert!(start <= end, "span starts after it ends");
        Self { file, start, end }
    }
}

/// A line and column, both counted from 1.
///
/// The column counts characters, not bytes, so the result is the same in
/// every implementation whatever its string encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// The line, counted from 1.
    pub line: usize,
    /// The column, counted in characters from 1.
    pub column: usize,
}

/// The files a load has read, by name and text.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    files: Vec<File>,
}

#[derive(Clone, Debug)]
struct File {
    name: String,
    text: String,
}

impl Sources {
    /// An empty list of files.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a file's name and text, already clean. Use `read` for bytes from disk.
    pub fn add(&mut self, name: impl Into<String>, text: impl Into<String>) -> FileId {
        self.files.push(File {
            name: name.into(),
            text: text.into(),
        });
        FileId(self.files.len() - 1)
    }

    /// The name a file was added with.
    pub fn name(&self, file: FileId) -> &str {
        &self.files[file.0].name
    }

    /// A file's text.
    pub fn text(&self, file: FileId) -> &str {
        &self.files[file.0].text
    }

    /// The line and column where `span` starts.
    pub fn position(&self, span: Span) -> Position {
        position(self.text(span.file), span.start)
    }
}

/// The line and column of byte `offset` in `text`.
fn position(text: &str, offset: usize) -> Position {
    let before = &text[..offset];
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    Position {
        line: before.matches('\n').count() + 1,
        column: before[line_start..].chars().count() + 1,
    }
}
