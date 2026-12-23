# Kugi

A small, strict config language for system software.

Kugi (koo-ghee, Japanese for "nail") is made of plain lines: each one is a
name followed by its value. A file means the same thing in every
programming language, and it never runs code.

> **Early development:** Kugi works and is tested, but it hasn't had its
> first release, and its API may still change.

## Example

```kugi
:: version 1

// pause idle timers while something is playing
monitor-media true
debounce 5s
inhibit-apps ["mpv", "firefox*"]

lock-screen {
  timeout 5m
  command "loginctl lock-session"
}

! suspend {
  timeout 30m
  command "systemctl suspend"
}

profile "gaming" {
  inhibit-apps ["steam_app_*", "*.exe"]
}
```

## Syntax

| Form | Example |
| --- | --- |
| Setting | `timeout 5m` |
| Block | `lock-screen { timeout 5m }` |
| Labeled block | `profile "gaming" { debounce 1s }` |
| Repeatable setting | `once "rook-shell"` then `once "stasis"` |
| Switched off | `! timeout 10m` |
| Directive | `:: include "conf.d/*.kugi"` |

Values carry their type in how they're written:

| Type | Examples |
| --- | --- |
| String | `"Welcome back"` `'C:\temp'` |
| Number | `42` `0xff` `1.5` |
| Boolean | `true` `false` |
| Choice | `warn` `never` |
| Duration | `300ms` `1h30m` |
| Size | `512KiB` `2GB` |
| Percent | `80%` |
| Color | `#88c0d0` |
| List | `["mpv", "vlc"]` |

Files can include others, so defaults go at the top of a config and
drop-ins at the bottom. Later files win:

```kugi
:: version 1
:: include "/usr/share/stasis/defaults.kugi"

debounce 5s

:: include? "conf.d/*.kugi"
```

An app can let some keys repeat. Each line adds a value or a block to
one list, so a drop-in adds to a list by writing the key again, like
`inhibit-apps "zoom"`. An empty list clears everything before it. Every
other key may be written once per block.

An app can also say that later files replace some entries whole, like
key bindings, so `bind "Mod+q" close` replaces
`bind "Mod+q" { spawn "foot" }` instead of merging into it.

## Rust

```toml
[dependencies]
kugi = { version = "0.1", features = ["serde"] }
```

Read a config into your own types with the `serde` feature:

```rust
use std::time::Duration;

#[derive(serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Settings {
    debounce: Duration,
    monitor_media: bool,
}

let settings: Settings = match kugi::from_file("/etc/stasis/stasis.kugi") {
    Ok(settings) => settings,
    Err(failed) => return eprintln!("{failed}"),
};
```

Or load it and look values up by path:

```rust
let loaded = kugi::load_file("/etc/stasis/stasis.kugi")?;
let timeout = loaded.config.get("lock-screen.timeout")?;
```

Name the keys that may repeat when loading:

```rust
let options = kugi::Options {
    repeatable: kugi::Repeatable::new(["autostart.once", "inhibit-apps"]),
    replaced: vec![String::from("keybinds.bind")],
    ..kugi::Options::from_env()
};
let settings: Settings = kugi::from_file_with("/etc/rook/rook.kugi", &options)?;
```

A failed load prints as a full report:

```text
error[bad-unit]: unknown duration unit M
 --> stasis.kugi:5:12
  |
5 |   timeout 5M
  |            ^
  |
  = hint: units are case-sensitive, so write m
```

## Command line

| Command | Does |
| --- | --- |
| `kugi check <file>` | Checks a file and its includes |
| `kugi fmt <file>` | Rewrites a file in the standard layout |
| `kugi eval <file>` | Prints the merged config as JSON |
| `kugi get <file> <path>` | Prints one value, like `profile.gaming.debounce` |

The command doesn't know which keys an app lets repeat. Name them with
`--repeat autostart.once`, or it guesses: a plain key written twice is a
warning, and reads as a list. Name keys replaced whole with
`--replace keybinds.bind`.

## License

[MIT](LICENSE)
