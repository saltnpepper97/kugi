# Kugi

A small, strict config language for system software.

Kugi (koo-ghee, Japanese for "nail") is made of plain lines: each one is a
name followed by its value. A file means the same thing in every
programming language, and it never runs code.

> **Early development:** Kugi is in the design phase. Nothing is stable yet.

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

-- suspend {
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
| Append to a list | `inhibit-apps + ["zoom"]` |
| Switched off | `-- timeout 10m` |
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

## License

[MIT](LICENSE)
