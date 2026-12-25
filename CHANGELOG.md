# Changelog

All notable changes to Kugi are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [0.1.1] - 2026-12-25

### Changed

- Kugi is on crates.io. Depend on `kugi = "0.1"`, and install the
  command with `cargo install kugi-cli`.

## [0.1.0] - 2026-12-25

### Added

- Errors carry one of the spec's fixed codes, such as `duplicate-key`,
  and point at a file, line and column. They are read through methods,
  like `error.code()`, and a result holding one is no bigger than its
  value.
- Files are read as UTF-8 with LF or CRLF line endings, and a byte order
  mark at the start is skipped. Invalid UTF-8 and a lone CR are
  `encoding` errors that point at the first bad spot.
- Keys are lowercase kebab-case. `lock_screen`, `LockScreen` and
  `lock--screen` are `syntax` errors with a hint showing the right form.
- Strings close on the line they open, and `"""` strings start their
  text on the next line. Control characters other than tab can't be
  written directly in a string.
- A `#` comment is a `syntax` error with a hint to use `//`.
- Strings read the escapes `\"`, `\\`, `\n`, `\t` and `\u{…}`; raw
  strings read none. A bad escape is a `bad-escape` error that points at
  the escape, and `\u{0}` is refused so every string fits in C.
- Only `true` and `false` are booleans. Any other unquoted word, such as
  `no`, is a choice.
- `"""` strings drop the closing line's indentation from every line.
  Each line must start with exactly that indentation, so tabs and spaces
  never mix, and blank lines become empty lines.
- Integers are signed 64-bit and may be written in decimal, `0x`, `0o`
  or `0b`, with single underscores between digits. Floats have digits on
  both sides of the point. Malformed numbers are `syntax` errors, and
  numbers that are too big are `out-of-range`.
- Durations such as `1h30m` read as whole milliseconds, using the units
  `d`, `h`, `m`, `s` and `ms` once each from largest to smallest. Parts
  after the first may be zero-padded, like `1h05m`. Sizes such as
  `512KiB` read as whole bytes, with `B` to `TB` counting in 1000s and
  `KiB` to `TiB` in 1024s. Both fit a signed 64-bit count.
- Unknown, missing, repeated and out-of-order units are `bad-unit` errors
  that point at the unit. A unit that is only wrong in case, like `5M`,
  gets a hint naming the right one.
- Percents read as fractions, so `80.5%` is 0.805. They are never
  negative and may be over 100.
- Colors read as `#rrggbb` or `#rrggbbaa` in either case, and are opaque
  unless alpha is written.
- A setting is a key, a space and its value, and top-level settings go
  one per line. `+5` gets a hint that numbers have no leading `+`.
- Blocks hold settings separated by commas or new lines, with one
  trailing comma allowed, and mean the same on one line or many. A
  quoted string after a key is a label when a value follows it on the
  same line, as in `profile "gaming" { … }`.
- Lists hold values separated by commas or new lines, like blocks.
- Kugi has no `+`. `key + [...]` is a `syntax` error whose hint says to
  repeat the key instead when the key is repeatable, and that the list
  can't be added to when it isn't.
- `! ` at the start of a line switches off the setting, block or list
  item after it, which must end its line. Switching off a block's
  opening line switches off the whole block. `--` is a `syntax` error
  with a hint that comments start with `//` and `!` switches config off.
- `::` directives read at the top level: `version`, `schema`, `defines`,
  `include` and `include?`. An unknown one is an `unknown-directive`
  error.
- Every file starts with `:: version 1`. A version line that is missing,
  not first, repeated, switched off or unsupported is a `bad-version`
  error.
- Comments belong to the entry they touch: the lines directly above it
  and the end of its last line. A comment followed by a blank line
  stands alone.
- A key or label written twice in one block is a `duplicate-key` error
  that names both lines. A key both labeled and unlabeled in one block
  is `mixed-labels`, and a list holding more than one type is
  `mixed-list`. Integers and floats may mix, and so may choices and
  blocks, so a list can hold actions like `[lock, { spawn "foot" }]`.
- Switched-off settings don't clash with live ones. Duplicates, mixed
  labels and mixed lists inside switched-off config are warnings, so
  they never stop a file from loading. Value mistakes there are still
  errors, so switched-off config can always be switched back on.
- When a file has more than one error, the first one in the file is
  reported.
- Blocks and lists nest at most 64 levels deep by default, so deep input
  stops with a `limit` error instead of exhausting the stack. Apps can
  change this and the other limits through `Limits`.
- Files merge into one config tree. Later files win: blocks merge key by
  key, labeled entries label by label, and any other value, lists
  included, is replaced. A key keeps the position where it first
  appeared. Switched-off config is left out.
- Apps can name repeatable keys by path, like `autostart.once`, through
  `Options::repeatable` and `Repeatable::new`. Labels are left out of
  the path, so `profile.inhibit-apps` names the key under every profile.
  Each line of a repeatable key adds a value, a block or a list's items
  to one list, which the app always gets as a list. Blocks are added as
  they are, never merged with each other, so ordered rules work. Later
  files add to the list, and an empty list clears everything before it.
  Lines keep their order and exact duplicates are kept. Items share one
  type, or it's `mixed-list`, and a repeatable key that is labeled or
  holds a list inside its list is `shape-change`. Every other key stays
  a `duplicate-key` error when written twice.
- Apps can name keys that later files replace whole through
  `Options::replaced`, like `keybinds.bind`. A later entry then takes
  the place of the earlier one instead of merging into it, so
  `bind "Mod+q" close` can replace `bind "Mod+q" { spawn "foot" }`.
- A later file that turns a block into a value, the reverse, or changes
  whether a key is labeled is a `shape-change` error that names both
  files.
- `load` reads a file and everything it includes into one config, all
  or nothing. An include takes effect where it is written. Paths are
  relative to the including file, and `~/` uses the home folder the app
  passes. `*` and `?` work in the last part of a path; matches load in
  filename order, hidden files are skipped and no match is fine.
- `include` of a missing file is `include-missing`, and `include?` skips
  it. A file that includes itself, directly or through others, is
  `include-cycle`; a file loaded twice otherwise is `include-twice`.
  Files compare by real path, so a link is the same file as its target.
- Apps can limit includes to a list of folders. An include outside them,
  even through a link, is `include-denied`.
- Loads stop with a `limit` error past 16 levels of includes, 256 files
  or a 1 MiB file by default.
- A load reports every file it read and every folder a wildcard include
  looked in, so an app can watch them.
- `StdFiles` loads from the file system, behind the default `std`
  feature. Without it, parsing and loading work in `no_std` through any
  `Files` the app provides.
- `load_file` is the short way in: it loads from the file system with the
  default options and `$HOME` as the home folder. A load keeps the files
  it read, so a failed load prints as its full report with `{}`.
  `load_file_with` and `from_file_with` take the app's own options, and
  `Options::from_env` gives the defaults with `$HOME`.
- `Config::to_json` writes the config as JSON by the spec's table:
  durations as whole milliseconds, sizes as whole bytes, percents as
  fractions, colors as lowercase `#rrggbbaa`, integers exactly and floats
  as the shortest text that reads back the same. Blocks and labeled
  entries are objects, in the order their keys first appeared.
  `Item::to_json` writes one value the same way.
- The shared test suite in `suite/`: one folder per case, holding
  `input.kugi` and either `expected.json` or `expected.error`, which
  names the code, file and line, like `duplicate-key input.kugi:6`. It
  starts with a case for every error code and for the main loading
  rules, and other implementations can run it as it is.
- `Error::report` draws an error or warning as a full report: the
  message, each line it points at with `^` under the main place and `-`
  under related ones, a section per file, and the hint. It is plain text
  by default, or colored with `Style::Ansi` for terminals. Markers line
  up after tabs and wide characters.
- `Config::get` returns the value a path names, like
  `lock-screen.timeout` or `profile.gaming.debounce`. Labels need quotes only when they hold dots, spaces or quotes,
  like `output."HDMI-A.1"`. When a path names nothing, the error says
  why, and a missing label lists the labels that exist.
- The `kugi` command, with `check`, `fmt`, `eval` and `get`:
  - `kugi check <file>` checks a file and its includes. It draws errors
    and warnings, in color on a terminal unless `NO_COLOR` is set.
  - `kugi fmt <file>` rewrites a file in the standard layout, and
    `kugi fmt --check <file>` exits 1 if it isn't in it, without writing.
  - `kugi eval <file>` prints the merged config as JSON.
  - `kugi get <file> <path>` prints one value. Text prints as it is, and
    anything else as JSON.
  - `--repeat <path>` names a repeatable key for `check`, `eval` and
    `get`, and `--replace <path>` a key replaced whole. Without
    `--repeat`, the command guesses: a plain key written twice in a block
    is a `duplicate-key` warning and reads as a list. A repeated block or
    label is still an error, since it is usually a mistake. `kugi fmt` keeps repeated lines
    as they are.

  Exit codes are 0 for success, 1 for an invalid config and 2 for a
  usage or file error. `~/` in includes uses `$HOME`.
- The `serde` feature reads a config into the app's own types, with
  `from_file` or `Loaded::deserialize`. Reading is strict: durations read
  only into `Duration` and colors only into `Color`, and text never stands
  for another type. Choices read into enums, a block with one key reads
  into the variant it names, and any other value reads into the variant
  named after its type, so `enum Fill { Auto, Color(Color) }` takes
  `auto` or `#88c0d0` without `#[serde(untagged)]`, which loses Kugi's
  types. Blocks and labeled entries read into
  maps, or into `Vec<(String, T)>` to keep the order they were written
  in. Keys are never renamed, so apps use
  `#[serde(rename_all = "kebab-case")]`. `#[serde(flatten)]` loses Kugi's
  types, and its error says so.
- A value that doesn't fit is reported at its line with the setting's
  full path, under three codes for reading into app types: `bad-value`,
  `missing-key` and `unknown-key`. A number that doesn't fit its field,
  like 300 for a `u8`, is `out-of-range`.
- `format` rewrites a file in the standard layout: two-space indent,
  single spaces, `{ a 1, b 2 }` and `[1, 2]` on one line, one entry per
  line otherwise, and single blank lines. Values, labels and comments
  keep their text, so a file means the same after formatting, and
  formatting twice gives the same file as once. A block or list keeps
  the form it was written in unless one line passes 100 characters.

[Unreleased]: https://github.com/saltnpepper97/kugi/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/saltnpepper97/kugi/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/saltnpepper97/kugi/releases/tag/v0.1.0
