# Kugi

A small, strict config language for system software.

Kugi (koo-ghee, Japanese for "nail") is made of plain lines: each one is a
name followed by its value. Values carry their type in how they're
written, so `5m` is a duration, `80%` a percent and `#88c0d0` a color, and
a file means the same thing in every programming language. It never runs
code.

```kugi
:: version 1

// pause idle timers while something is playing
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

:: include? "conf.d/*.kugi"
```

- **Strict:** strings are quoted, keys are written once per block, and
  mistakes are errors with the file, line and a hint.
- **Layered:** includes load where they're written and later files win,
  so defaults go at the top and drop-ins at the bottom.
- **Easy to tinker with:** `!` switches a line or a whole block off
  without deleting it.
- **No surprises:** no variables, conditionals, environment lookups or
  null.

The [spec](docs/spec.md) covers every rule.

## Rust

```toml
[dependencies]
kugi = { git = "https://github.com/saltnpepper97/kugi", tag = "v0.1.0", features = ["serde"] }
```

```rust
#[derive(serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Settings {
    debounce: std::time::Duration,
    inhibit_apps: Vec<String>,
}

let settings: Settings = kugi::from_file("/etc/stasis/stasis.kugi")?;
```

An app can name keys that repeat, each line adding to one list, and keys
that later files replace whole, like key bindings:

```rust
let options = kugi::Options {
    repeatable: kugi::Repeatable::new(["inhibit-apps"]),
    replaced: vec![String::from("keybinds.bind")],
    ..kugi::Options::from_env()
};
let settings: Settings = kugi::from_file_with("/etc/stasis/stasis.kugi", &options)?;
```

The core has no required dependencies and parses in `no_std` with
`alloc`.

## Command line

```sh
cargo install --git https://github.com/saltnpepper97/kugi --tag v0.1.0 kugi-cli
```

```text
kugi check <file>         check a file and its includes
kugi fmt <file>           rewrite it in the standard layout
kugi eval <file>          print the merged config as JSON
kugi get <file> <path>    print one value, like lock-screen.timeout
```

## License

[MIT](LICENSE)
