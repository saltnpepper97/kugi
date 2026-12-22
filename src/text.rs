//! Turning a file's bytes into clean text.
//!
//! Everything after this step sees valid UTF-8 with LF line endings and no
//! byte order mark.

use alloc::string::String;

use crate::error::{Code, Error, Label};
use crate::source::{FileId, Sources, Span};

const BOM: &[u8] = b"\xEF\xBB\xBF";

impl Sources {
    /// Adds a file from its bytes.
    ///
    /// Skips a byte order mark at the start and reads CRLF as LF. Invalid
    /// UTF-8 and a CR without an LF after it are `encoding` errors, and the
    /// first one in the file is reported. A failed file is still added, so
    /// the error can show where it is.
    pub fn read(&mut self, name: impl Into<String>, bytes: &[u8]) -> Result<FileId, Error> {
        let bytes = bytes.strip_prefix(BOM).unwrap_or(bytes);
        let (valid, invalid_at) = match core::str::from_utf8(bytes) {
            Ok(text) => (text, None),
            Err(error) => {
                let valid_up_to = error.valid_up_to();
                let valid = core::str::from_utf8(&bytes[..valid_up_to])
                    .expect("from_utf8 checked the bytes before valid_up_to");
                (valid, Some(valid_up_to))
            }
        };

        if let Some(at) = lone_cr(valid) {
            let file = self.add(name, String::from_utf8_lossy(bytes));
            return Err(Error::new(
                Code::Encoding,
                "carriage return without a line feed",
                Label::new(Span::new(file, at, at + 1)),
            )
            .with_hint("save the file with LF or CRLF line endings"));
        }

        if let Some(at) = invalid_at {
            // Lossy decoding keeps the valid text before `at` unchanged and
            // shows the bad bytes as U+FFFD, which is three bytes long.
            let file = self.add(name, String::from_utf8_lossy(bytes));
            return Err(Error::new(
                Code::Encoding,
                "file is not valid UTF-8",
                Label::new(Span::new(file, at, at + '\u{FFFD}'.len_utf8()))
                    .with_text("invalid byte here"),
            ));
        }

        Ok(self.add(name, valid.replace("\r\n", "\n")))
    }
}

/// The byte offset of the first CR that isn't followed by LF.
fn lone_cr(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    bytes
        .iter()
        .enumerate()
        .find(|&(at, &byte)| byte == b'\r' && bytes.get(at + 1) != Some(&b'\n'))
        .map(|(at, _)| at)
}
