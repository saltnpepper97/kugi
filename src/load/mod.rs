//! Loading a file and everything it includes into one config.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "the loader uses its paths from its next commit")
)]

pub(crate) mod path;
