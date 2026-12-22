use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use serde::Deserialize;

use super::MemoryFiles;
use crate::{Color, Options, load};

fn read<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T, String> {
    let files = MemoryFiles::default().with("/app.kugi", &format!(":: version 1\n{text}"));
    let loaded =
        load(&files, "/app.kugi", &Options::default()).map_err(|failed| format!("{failed}"))?;
    loaded.deserialize::<T>().map_err(|failed| {
        let line = failed.sources.position(failed.error.primary().span).line;
        let hint = failed
            .error
            .hint()
            .map_or(String::new(), |hint| format!(" | {hint}"));
        format!(
            "{} {line}: {}{hint}",
            failed.error.code(),
            failed.error.message()
        )
    })
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
struct Settings {
    debounce: Duration,
    monitor_media: bool,
    inhibit_apps: Vec<String>,
    lock_screen: LockScreen,
    profile: BTreeMap<String, Profile>,
    bind: BTreeMap<String, Action>,
    border: Color,
    cache: u64,
    volume: f64,
    ratio: f64,
    log: Option<String>,
}

#[derive(Debug, Deserialize, PartialEq)]
struct LockScreen {
    timeout: Duration,
    command: String,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Profile {
    debounce: Duration,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum Action {
    Close,
    Spawn(String),
}

const STASIS: &str = r#"monitor-media true
debounce 1m30s
inhibit-apps ["mpv", "firefox*"]
lock-screen { timeout 5m, command "swaylock" }
profile "gaming" { debounce 1s }
bind "Super+q" close
bind "Super+Return" { spawn "foot" }
border #88c0d0
cache 2KiB
volume 80%
ratio 2
"#;

// The spec's types read into the app's own: durations into Duration,
// labeled entries into maps, choices and one-key blocks into enums.
#[test]
fn configs_read_into_app_types() {
    let settings: Settings = read(STASIS).unwrap();
    assert_eq!(
        settings,
        Settings {
            debounce: Duration::from_secs(90),
            monitor_media: true,
            inhibit_apps: alloc::vec![String::from("mpv"), String::from("firefox*")],
            lock_screen: LockScreen {
                timeout: Duration::from_secs(300),
                command: String::from("swaylock")
            },
            profile: BTreeMap::from([(
                String::from("gaming"),
                Profile {
                    debounce: Duration::from_secs(1)
                }
            )]),
            bind: BTreeMap::from([
                (String::from("Super+q"), Action::Close),
                (
                    String::from("Super+Return"),
                    Action::Spawn(String::from("foot"))
                ),
            ]),
            border: Color {
                red: 0x88,
                green: 0xc0,
                blue: 0xd0,
                alpha: 0xff
            },
            cache: 2048,
            volume: 0.8,
            ratio: 2.0,
            log: None,
        },
    );
}

fn with(line: &str) -> String {
    format!("{STASIS}{line}\n")
}

// Types never change silently, and each problem points at its line and
// names its setting.
#[test]
fn values_that_dont_fit_are_reported_at_their_line() {
    let replaced = |from: &str, to: &str| STASIS.replace(from, to);
    for (text, expected) in [
        (
            replaced("debounce 1m30s", "debounce \"90s\""),
            "bad-value 3: debounce must be a duration, like 5m, but it is text | anything in quotes is text, so write it without them",
        ),
        (
            replaced("debounce 1m30s", "debounce 90000"),
            "bad-value 3: debounce must be a duration, like 5m, but it is an integer",
        ),
        (
            replaced("cache 2KiB", "cache 5m"),
            "bad-value 10: cache must be an integer, but it is a duration | read durations into std::time::Duration",
        ),
        (
            replaced("\"swaylock\"", "5"),
            "bad-value 5: lock-screen.command must be text, but it is an integer",
        ),
        (
            replaced("[\"mpv\", \"firefox*\"]", "[1]"),
            "bad-value 4: inhibit-apps item 1 must be text, but it is an integer",
        ),
        (
            replaced("{ debounce 1s }", "{ debounce yes }"),
            "bad-value 6: profile.gaming.debounce must be a duration, like 5m, but it is a choice",
        ),
        (
            replaced("\"Super+q\" close", "\"Super+q\" \"close\""),
            "bad-value 7: bind.Super+q must be one of close or spawn, but it is text | write close without quotes, since it is a choice",
        ),
        (
            replaced("\"Super+q\" close", "\"Super+q\" quit"),
            "bad-value 7: bind.Super+q can't be quit | it can be close or spawn",
        ),
        (
            replaced("monitor-media true", "monitor-media yes"),
            "bad-value 2: monitor-media must be true or false, but it is a choice",
        ),
        (
            replaced("border #88c0d0", "border \"#88c0d0\""),
            "bad-value 9: border must be a color, like #88c0d0, but it is text | anything in quotes is text, so write it without them",
        ),
    ] {
        assert_eq!(read::<Settings>(&text).unwrap_err(), expected, "{text}");
    }
}

#[test]
fn missing_settings_name_their_path() {
    let missing_command = STASIS.replace(", command \"swaylock\"", "");
    assert_eq!(
        read::<Settings>(&missing_command).unwrap_err(),
        "missing-key 5: lock-screen.command is not set | the app needs this setting",
    );
    // A missing top-level setting points at the start of the main file.
    assert_eq!(
        read::<Settings>(&STASIS.replace("debounce 1m30s\n", "")).unwrap_err(),
        "missing-key 1: debounce is not set | the app needs this setting",
    );
}

// Unknown settings are allowed, unless the app refuses them.
#[test]
fn unknown_settings_are_refused_only_when_the_app_asks() {
    read::<Settings>(&with("extra 1")).unwrap();

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[expect(dead_code, reason = "only the error is checked")]
    struct Strict {
        debounce: Duration,
    }
    assert_eq!(
        read::<Strict>("debounce 1s\ndebounc 2s").unwrap_err(),
        "unknown-key 3: debounc is not a setting the app knows | the settings here are debounce",
    );
}

#[test]
fn numbers_that_dont_fit_are_out_of_range() {
    #[derive(Debug, Deserialize)]
    #[expect(dead_code, reason = "only the error is checked")]
    struct Small {
        level: u8,
    }
    assert_eq!(
        read::<Small>("level 300").unwrap_err(),
        "out-of-range 2: level is 300, which doesn't fit in u8"
    );
    assert_eq!(
        read::<Small>("level -1").unwrap_err(),
        "out-of-range 2: level is -1, which doesn't fit in u8"
    );
}
