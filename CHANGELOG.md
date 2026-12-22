# Changelog

All notable changes to Kugi are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- Errors carry one of the spec's fixed codes, such as `duplicate-key`,
  and point at a file, line and column.
- Files are read as UTF-8 with LF or CRLF line endings, and a byte order
  mark at the start is skipped. Invalid UTF-8 and a lone CR are
  `encoding` errors that point at the first bad spot.
- Keys are lowercase kebab-case. `lock_screen`, `LockScreen` and
  `lock--screen` are `syntax` errors with a hint showing the right form.
