//! Limits that protect programs reading files they don't trust.

/// How far a load may go before it stops with a `limit` error. Apps can
/// change any of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The largest file, in bytes.
    pub file_size: usize,
    /// How deep blocks and lists may nest.
    pub nesting: usize,
    /// How deep includes may nest.
    pub include_nesting: usize,
    /// How many files one load may read.
    pub files: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file_size: 1024 * 1024,
            nesting: 64,
            include_nesting: 16,
            files: 256,
        }
    }
}
