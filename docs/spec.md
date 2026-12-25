# Kugi design spec

Kugi is a small, strict config language for system software. Each line is a name followed by its value, and a file means the same thing in every programming language. This is draft 1 of language version 1.

## Overview

Kugi (koo-ghee, Japanese for “nail”) replaces RUNE. Files end in `.kugi`. A Stasis config looks like this:

```
:: version 1

// pause idle timers while something is playing
monitor-media true
debounce 5s
inhibit-apps ["mpv", "firefox*"]

lock-screen {
  timeout 5m
  command "loginctl lock-session"
  notify { before 10s, message "Locking in 10 seconds" }
}

! suspend {
  timeout 30m
  command "systemctl suspend"
}

profile "gaming" {
  inhibit-apps ["steam_app_*", "*.exe"]
}
```

### Design rules

1. Every line reads as “this is that”.
2. There is one way to write each structure. The formatter settles spacing and layout.
3. Nothing is guessed. Strings are quoted, types never change silently, and indentation never changes the meaning.
4. Every group has a visible start and end.
5. A file is data. It never runs code.
6. The same file, loaded with the same repeatable keys, gives the same result in every implementation.

A new feature has to keep rule 1 true and fix a problem someone can name.

### Left out on purpose

Kugi has no variables, references, conditionals, environment lookups, string interpolation, null, type annotations or implicit tables. It has no `=`. It has no `+` either: lists grow across files through repeatable keys. Keys are never converted between naming styles.

## Files and text

A Kugi file is UTF-8 text ending in `.kugi`, with one statement per line at the top level.

- **Encoding:** invalid UTF-8 is an error. A byte order mark at the start is skipped.
- **Line endings:** LF or CRLF. CRLF is read as LF. A lone CR is an error.
- **Whitespace:** spaces and tabs separate words and mean nothing else.
- **Comments:** `//` starts a comment that runs to the end of the line. There is no block comment.
- **Comment ownership:** a comment directly above a statement belongs to it, and so does one at the end of its line. A comment followed by a blank line stands alone. Tools move owned comments with their statement.

### Keys

A key is lowercase kebab-case: letters and digits in groups joined by single hyphens, starting with a letter. `lock-screen` is a key. `lock_screen`, `LockScreen` and `lock--screen` are errors.

No key name is reserved, so an app can have a setting called `include`, `version` or `true`. Names that need capitals, spaces or symbols go in a label.

## Statements

A file is made of settings, some of which hold a block of more settings.

| Form | Example |
| --- | --- |
| Setting | `timeout 5m` |
| Block | `lock-screen { timeout 5m }` |
| Labeled setting | `bind "Super+q" close` |
| Labeled block | `profile "gaming" { debounce 1s }` |
| Repeatable setting | `once "rook-shell"` then `once "stasis"` |
| Switched off | `! timeout 10m` |
| Directive | `:: include "conf.d/*.kugi"` |

### Blocks

The opening `{` sits on the same line as its key. Inside a block, statements are separated by a newline or a comma, and one trailing comma is allowed. A block can be written on one line or many with the same meaning. Blocks nest.

### Labels

A label is one quoted string between a key and its value. It names one entry in a group, so `profile "gaming"` and `profile "presenting"` are two entries under `profile`. Within one block, a key is either always labeled or never labeled.

### Duplicates

Writing the same key twice in one block is an error, and so is repeating a label under the same key. The error names both lines. A key the app marks repeatable is the exception, described under Repeatable keys. Later files may override earlier ones, as described under Layering.

### Repeatable keys

An app can name keys that may appear more than once in a block. Each line then adds to one list. The app names them by path when it loads a file, such as `autostart.once`, or its schema marks them. Labels are left out of the path, so `profile.inhibit-apps` names the key under every profile. Every other key stays strict. In Rook, `once`, `on-reload` and `always` are repeatable:

```
autostart {
  once "rook-shell"
  once "stasis"
  ! once "mako"
  always "~/.config/rook/colours.sh"
}
```

Rook gets `once` as `["rook-shell", "stasis"]` and `always` as `["~/.config/rook/colours.sh"]`.

- **Values:** each line takes a single value or a list, and the two mix: `once ["a", "b"]` then `once "c"` gives `a`, `b`, `c`. A list adds its items, so an item is never itself a list. A block is added as it is and never merged with the others, so ordered rules work.
- **Always a list:** the app gets a list even when the key is written once. A key written nowhere is absent, like any other setting.
- **Order:** items keep the order they were written in, across lines and files.
- **One type:** all items share one type, as in any list. Integers and floats may mix, and so may choices and blocks. Anything else is a `mixed-list` error.
- **Layering:** later files add to the list instead of replacing it.
- **Clearing:** an empty list, like `once []`, clears every item before it, including items from earlier files. Lines after it add as normal.
- **Switched off:** lines marked `!` don’t count.
- **Exact duplicates are kept.** The app decides what to do with them.
- **No labels:** a repeatable key can’t be labeled, which is a `shape-change` error.

The formatter keeps each line as written and never joins them into one list, so each item can be switched off on its own.

Kugi has no `+` for adding to a list. Writing `key + [...]` is a `syntax` error. Its hint says “repeat the key instead” when the key is repeatable, and “this list can’t be added to” when it isn’t.

Stasis marks `inhibit-apps` repeatable, so a drop-in in `conf.d/` adds an app with one line:

```
:: version 1
inhibit-apps "zoom"
```

**Advice for app authors:** if someone might want to add to a list from another file, make it repeatable. Leave a list strict only when the whole list should be replaced at once.

## Values

Every value’s type is clear from how it is written, without a schema.

| Type | Examples | Rules |
| --- | --- | --- |
| String | `"Welcome back"` | Always quoted. Escapes: `\"` `\\` `\n` `\t` `\u{1F98E}` |
| Raw string | `'C:\temp'` | No escapes. Can’t contain `'` |
| Integer | `42` `-3` `1_000` `0xff` `0o644` `0b1010` | Signed 64-bit. No leading zeros or `+` |
| Float | `1.5` `-0.25` | 64-bit, rounded once to the nearest value. Digits on both sides of the point. No exponent, NaN or infinity |
| Boolean | `true` `false` | Nothing else counts as a boolean |
| Choice | `warn` `never` | An unquoted word, written like a key |
| Duration | `300ms` `5m` `1h30m` | Units `d h m s ms`, whole numbers, largest first |
| Size | `512KiB` `2GB` | `B`; `KiB` to `TiB` count in 1024s; `KB` to `TB` count in 1000s |
| Percent | `80%` `12.5%` | Never negative. May be over 100 |
| Color | `#88c0d0` `#88c0d0cc` | Six or eight hex digits |
| List | `["mpv", "vlc"]` | Items share one type, but integers and floats mix, and so do choices and blocks |
| Block | `{ width 2 }` | Keeps the order it was written in |

- **There is no null.** Leave a setting out and the app uses its default.
- **Units are case-sensitive.** `5m` is five minutes and `5M` is an error.
- **Choices are not guessed at.** `no` is the word “no”, never `false`. The app or its schema decides which words a setting accepts.
- **Lists** are separated like blocks, by newlines or commas. Integers and floats may be mixed, and each keeps its own type. Choices and blocks may be mixed too, so a list can hold actions like `[lock, { spawn "foot" }]`. An empty list fits any type.
- **Strings are literal.** `"$HOME"` is five characters of text. The character `\u{0}` is not allowed, because C strings can’t hold it.
- **Paths, addresses, ports and globs** are strings that a schema can check.

### Multi-line strings

Text starts on the line after `"""`. The closing `"""` stands on its own line, and its indentation is removed from every line above it. A line indented less than that is an error. The last newline is not part of the string, and escapes work as usual.

```
message """
  Locking soon.
    Move the mouse to stay.
  """
```

## Switching config off

`!` at the start of a line switches off the setting, block, list item or directive that follows it. The app never sees switched-off config. Kugi has no `--`, which is a comment in Lua and SQL: it is a syntax error whose hint says that comments start with `//` and `!` switches config off.

```
dpms {
  timeout 6m
  ! timeout 10m
}

! suspend {
  timeout 30m
  command "systemctl suspend"
}
```

- **Placement:** `!` comes first on its line and is followed by a space. What it switches off must end its own line.
- **Blocks:** marking the opening line switches off everything up to the matching `}`. Nothing inside needs a mark.
- **Duplicates:** switched-off settings don’t count, so an alternative value can sit beside the live one.
- **Still read:** switched-off config must be valid Kugi text. Wrong types, unknown keys and duplicates inside it are warnings, so it can’t stop a file from loading.
- **Version line:** `:: version` can’t be switched off.

Switching a setting off is different from turning a feature off. `! dpms { ... }` means “I didn’t write this”, so an earlier file or the app’s default applies. `dpms { enabled false }` tells the app not to use DPMS.

## Directives and layering

Lines starting with `::` are instructions to the loader. They appear only at the top level, and an unknown one is an error.

| Directive | Meaning |
| --- | --- |
| `:: version 1` | The version of the Kugi language. Required, and the first statement in every file |
| `:: schema "stasis" 2` | The app schema and schema version this file follows. Optional |
| `:: include "path"` | Load another file at this point. A missing file is an error |
| `:: include? "path"` | The same, but a missing file is skipped |
| `:: defines "stasis" 2` | Marks a schema file |

A comment may sit above `:: version 1`, so a file can open with a line saying what it is and who wrote it.

### Includes

- Paths are relative to the file that contains the directive.
- A leading `~/` uses the home folder the app passes to the loader. If the app passes none, it is an error.
- `*` and `?` work in the last part of a path. Matches load in the byte order of their names, hidden files are skipped, and no match is fine.
- Loading a file twice is an error, including through a cycle.
- The app can limit which folders includes may read from.

### Later wins

The loader reads from top to bottom, and an include takes effect where it is written. Defaults go at the top of the main file, and drop-ins go at the bottom:

```
:: version 1
:: include "/usr/share/stasis/defaults.kugi"

debounce 5s

:: include "conf.d/*.kugi"
```

1. Blocks merge key by key. Labeled entries merge label by label. A key the app replaces whole, like `keybinds.bind`, takes each new entry as it stands instead, so `bind "Mod+q" close` can replace `bind "Mod+q" { spawn "foot" }`.
2. Any other value replaces the earlier one, lists included. A repeatable key is the exception: each line adds to the earlier list, and an empty list clears it.
3. A file can’t turn a block into a plain value or the reverse, or change whether a key is labeled, unless the key is replaced whole.
4. A key keeps the position where it first appeared. New keys go last.

## Data model and JSON

Loading produces one plain tree that maps to JSON the same way everywhere, given the same repeatable keys.

| Kugi | JSON |
| --- | --- |
| String, raw string | string |
| Choice | string |
| Integer | number, written exactly |
| Float | number |
| Boolean | boolean |
| Duration | whole milliseconds |
| Size | whole bytes |
| Percent | fraction rounded once from the written digits, so `80%` is `0.8` |
| Color | `"#rrggbbaa"` in lowercase, with `ff` when no alpha is given |
| List | array |
| Repeatable key | array, even when written once |
| Block | object |
| Labeled entries | object keyed by label |

The library keeps more than JSON can: each value’s original type, whether its key is labeled, and the file and line that set it, for each item of a repeatable key too. JavaScript readers should know that integers beyond 2^53 lose precision in ordinary JSON parsers. Floats are written as the shortest text that reads back as the same 64-bit value.

### Example

```
:: version 1
border { width 2, active #88c0d0 }
bind "Super+Return" { spawn "foot" }
bind "Super+q" close
```

```json
{
  "border": { "width": 2, "active": "#88c0d0ff" },
  "bind": {
    "Super+Return": { "spawn": "foot" },
    "Super+q": "close"
  }
}
```

## Grammar

The grammar needs no backtracking beyond one value: after a key and a quoted string, the parser looks ahead on the same line to see whether the string was a label.

Notation: `?` optional, `*` any number, `+` one or more, `|` choice, `S` one or more spaces or tabs. Optional spaces are allowed around punctuation and are not shown.

```
file       = gap version ( newline line )*
line       = ( off? ( statement | directive ) )? comment?
version    = "::" S "version" S integer comment?
directive  = "::" S ( "schema"  S string S integer
                    | "defines" S string S integer
                    | "include" "?"? S string )

statement  = key S ( label S )? value
off        = "!" S
label      = string | raw
key        = [a-z] [a-z0-9]* ( "-" [a-z0-9]+ )*

value      = string | raw | multiline | boolean | choice
           | duration | size | percent | color
           | float | integer | list | block
block      = "{" gap ( entry ( sep entry )* sep? )? gap "}"
list       = "[" gap ( item  ( sep item  )* sep? )? gap "]"
entry      = off? statement
item       = off? value
sep        = "," gap | comment? newline gap
gap        = ( comment? newline )*
comment    = "//" ( any character except newline )*

boolean    = "true" | "false"
choice     = key, but not a boolean
digits     = "0" | [1-9] [0-9]* ( "_" [0-9]+ )*
integer    = "-"? digits
           | "0x" hex+ ( "_" hex+ )*
           | "0o" [0-7]+ ( "_" [0-7]+ )*
           | "0b" [01]+ ( "_" [01]+ )*
float      = "-"? digits "." [0-9]+
percent    = digits ( "." [0-9]+ )? "%"
duration   = ( digits ( "d" | "h" | "m" | "s" | "ms" ) )+
size       = digits ( "B" | "KB" | "MB" | "GB" | "TB"
                    | "KiB" | "MiB" | "GiB" | "TiB" )
color      = "#" six or eight hex
hex        = [0-9a-fA-F]

string     = '"' ( escape | any except '"' "\" newline control )* '"'
raw        = "'" ( any except "'" newline control )* "'"
multiline  = '"""' newline text-lines '"""'
escape     = "\" ( '"' | "\" | "n" | "t" | "u{" 1 to 6 hex "}" )
```

Three rules sit outside the grammar:

- An `off` mark is the first thing on its line, and what it switches off ends its line. One trailing comma or comment is allowed after it.
- Each duration unit appears at most once, in the order `d h m s ms`.
- Control characters other than tab are errors inside strings.

## Errors and limits

Every error has a fixed code, a file, a line and a column. The wording can differ between implementations, but the code and line can’t. When a file has several errors, the first in the file is reported, and files are read in load order.

```
error[duplicate-key]: dpms is defined twice
  --> stasis.kugi:31:1
   |
22 | dpms {
   | ---- first defined here
31 | dpms {
   | ^^^^ defined again here
   = hint: merge them, or switch one off with !
```

| Code | Raised when |
| --- | --- |
| `encoding` | The file is not valid UTF-8 or contains a lone CR |
| `syntax` | The text doesn’t match the grammar |
| `bad-escape` | A string has an unknown or invalid escape |
| `bad-unit` | A number has an unknown unit, or duration units repeat or are out of order |
| `out-of-range` | A number doesn’t fit in a signed 64-bit integer |
| `duplicate-key` | A key that isn’t repeatable, or a label, repeats in one block of one file |
| `mixed-labels` | A key is both labeled and unlabeled in one block |
| `mixed-list` | A list, or a repeatable key across its lines, holds more than one type |
| `shape-change` | A later file changes a block to a plain value, the reverse, or its labeling, or a repeatable key is labeled or holds a list inside its list |
| `bad-version` | The version line is missing, not first, repeated or unsupported |
| `unknown-directive` | A `::` line names no known directive |
| `include-missing` | A required include doesn’t exist, can’t be read or needs a home folder the app didn’t pass |
| `include-cycle` | A file includes itself, directly or through others |
| `include-twice` | A file is loaded a second time without a cycle |
| `include-denied` | An include points outside the folders the app allows |
| `limit` | A limit below is exceeded |

### Limits

These defaults protect programs that read untrusted files. An app can change them.

| Limit | Default |
| --- | --- |
| File size | 1 MiB |
| Nesting of blocks and lists | 64 levels |
| Nesting of includes | 16 levels |
| Files in one load | 256 |

## Schemas

A schema is a Kugi file that describes an app’s settings. It is planned for stage 3 and isn’t frozen. Version 1 of the language works without one.

```
:: version 1
:: defines "stasis" 2

field "log-level" {
  type choice
  options [error, warn, info, debug]
  default info
}

field "debounce" {
  type duration
  default 5s
  max 1m
  doc "Wait this long before acting on idle"
}

field "inhibit-apps" { type list, items glob, repeat true, default [] }

field "lock-screen" {
  type block
  field "timeout" { type duration, allow [never], default 5m }
  field "command" { type string, required true }
}

field "profile" { type block, labeled true }

migrate "1" {
  rename "lock" "lock-screen"
}
```

Setting names are labels on `field`, so an app can have a setting called `type` or `default` without a clash.

A field with `repeat true` is a repeatable key. Its type is a list whose items are values or blocks, never lists. A field with `replace true` is replaced whole by later files, as key bindings are. Rook’s schema marks its autostart keys like this:

```
field "autostart" {
  type block
  field "once" { type list, items string, repeat true }
  field "on-reload" { type list, items string, repeat true }
  field "always" { type list, items path, repeat true }
}
```

A schema provides:

- **Checking:** wrong types, missing required settings, out-of-range values and unknown keys, with the nearest known name suggested.
- **Defaults** that are filled in when a setting is absent.
- **Extra string types:** `path`, `glob`, `address` and `port`. A `path` resolves against the file that set it.
- **Secrets:** a field with `secret true` is hidden in all tool output.
- **Editor help and reference docs** from the `doc` text.
- **Generated types** for Rust, C, Zig, Go and other languages.
- **Migration:** `migrate "1"` lists the changes from schema version 1 to 2.

Packages install schemas in `/usr/share/kugi/schemas/`, where tools find them from the `:: schema` line.

## Library and CLI

One Rust core does the parsing, merging and editing. Other languages reach it through a C interface, and scripts use the `kugi` command.

### Library

- **All or nothing:** a load returns a complete result or an error. A running app keeps its old config when the new one is broken.
- **Repeatable keys:** the app passes the paths of its repeatable keys in the load options, such as `autostart.once`, or loads with its schema. Every other key stays strict, so writing it twice is a `duplicate-key` error.
- **Replaced keys:** the app passes the paths of keys whose entries later files replace whole, such as `keybinds.bind`.
- **Enums:** with serde, a choice reads into a unit variant, a block with one key into the variant that key names, and any other value into the variant named after its type. A setting can then take a word or a value, like `auto` or `#88c0d0`.
- **Files to watch:** a load reports every file it read and every folder a wildcard include looked in.
- **Origins:** any value can say which file and line set it.
- **Changes** (stage 2): comparing two loaded configs returns the paths that differ, so a reload touches only what changed.
- **Overrides** (stage 2): a value can say what earlier value it overrode.
- **Small:** the core has no required dependencies. Parsing works in `no_std` with `alloc`, and loading files needs `std`. Serde support is an optional feature.
- **Separate tools:** the CLI and language server are their own crates, so an app never pulls them in.

| Language | Package | Use |
| --- | --- | --- |
| Rust | `kugi` | Native |
| C and C++ | `libkugi`, `kugi.h` | C interface |
| Zig | `kugi` | C interface |
| Go | `kugi` | C interface |

### Command line

| Command | Does | Stage |
| --- | --- | --- |
| `kugi check <file>` | Checks a file and its includes | 1 |
| `kugi fmt <file>` | Rewrites a file in the standard layout | 1 |
| `kugi eval <file>` | Prints the merged result as JSON | 1 |
| `kugi get <file> <path>` | Prints one value | 1 |
| `kugi set <file> <path> <value>` | Changes one value and keeps comments and layout | 2 |
| `kugi off <file> <path>`, `kugi on ...` | Adds or removes the `!` mark | 2 |
| `kugi why <file> <path>` | Shows which file and line set a value, and what it overrode | 2 |
| `kugi diff <a> <b>` | Compares meaning and ignores layout | 2 |
| `kugi doc`, `gen`, `migrate`, `lsp` | Schema and editor tools | 3 |

A path joins keys with dots and puts labels in quotes: `lock-screen.timeout` or `profile."gaming".debounce`.

The tools find an app’s repeatable keys in its schema, through the `:: schema` line. `--repeat <path>` names one more and can be given several times. Without either, a tool can’t know which keys repeat. A plain key written twice in one block is then a `duplicate-key` warning instead of an error, and `kugi eval` shows its lines as a list. A key written once stays a plain value there. A repeated label or mix of types is still an error, and so is a repeated block, which is usually a mistake. `--replace <path>` names a key replaced whole.

Exit codes are 0 for success, 1 for an invalid config and 2 for a usage or file error.

## Conformance and stages

An implementation is Kugi version 1 if it passes the shared test suite. Each case is a folder with an `input.kugi` file and one of these:

- `expected.json`: the exact merged result
- `expected.error`: the error code, file and line

It may also have:

- `repeat`: the case’s repeatable keys as paths, one per line
- `replace`: the case’s keys replaced whole, as paths, one per line

The suite covers every rule in this spec and every error code. It lives apart from the Rust code, so a separate Go or Zig parser can use it.

### Stages

1. **Language:** parser, includes, merging, test suite, serde support, and `check`, `fmt`, `eval` and `get`. Ships with the Stasis rewrite.
2. **Editing and tracing:** `set`, `off`, `on`, `why`, `diff`, change reports, overrides and the C interface. Rook uses the change report for live reloads.
3. **Schemas:** checking, defaults, docs, generated types, migration and the language server.

Stage 1 is done when the real Stasis config loads through Kugi, the suite passes, and `kugi fmt` run twice gives the same file as running it once.

## Open questions

- [ ] **Removing a value:** should a later file be able to unset something an earlier file set? This draft says no. Until then, an app can accept a word such as `none` to mean off, like `bind "Mod+q" none` for a key replaced whole.
- [ ] **Shorter durations:** do any apps need microseconds? This draft stops at milliseconds.
- [ ] **Migration:** should `migrate` convert values, such as a plain `300` to `5m`, or only rename keys?
- [ ] **Icon:** the mark is a nail cover with four pointed petals, in one color. A detailed version is for large sizes, and a simple one with a round hole is for files and terminals. How does it get into terminal icon fonts such as Nerd Fonts?
