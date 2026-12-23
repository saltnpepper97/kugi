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

#[derive(Debug, Deserialize, PartialEq)]
struct Step {
    timeout: Duration,
}

/// The steps as names and timeouts in seconds, in the order read.
fn steps(text: &str) -> Result<Vec<(String, u64)>, String> {
    let steps: Vec<(String, Step)> = read(text)?;
    Ok(steps
        .into_iter()
        .map(|(name, step)| (name, step.timeout.as_secs()))
        .collect())
}

// Blocks and labeled entries read as name and value pairs in the order
// they were written, so apps keep the order without another crate.
#[test]
fn blocks_read_as_ordered_pairs() {
    let names = |pairs: Vec<(String, u64)>| {
        pairs
            .into_iter()
            .map(|(name, secs)| format!("{name} {secs}"))
            .collect::<Vec<_>>()
    };
    let text = "startup { timeout 0s }\ndim { timeout 2m }\nbrightness { timeout 1m }";
    assert_eq!(
        names(steps(text).unwrap()),
        ["startup 0", "dim 120", "brightness 60"]
    );

    #[derive(Debug, Deserialize)]
    struct Plan {
        step: Vec<(String, Step)>,
    }
    let plan: Plan =
        read("step \"zz\" { timeout 1s }\nstep \"\" { timeout 2s }\nstep \"aa\" { timeout 3s }")
            .unwrap();
    let order: Vec<&str> = plan.step.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(order, ["zz", "", "aa"]);

    // Each pair's value is still read strictly, at its line.
    assert_eq!(
        steps("startup { timeout 0s }\ndim { timeout \"2m\" }").unwrap_err(),
        "bad-value 3: dim.timeout must be a duration, like 5m, but it is text | anything in quotes is text, so write it without them",
    );
    // A block can't stand for a list of plain values.
    assert_eq!(
        read::<Vec<Step>>("startup { timeout 0s }").unwrap_err(),
        "bad-value 1: the config is a block, so read it into a map or a list of pairs, like Vec<(String, T)>",
    );
}

// Flatten reads values without their Kugi types; the hint says so.
#[test]
fn flatten_gets_a_hint_naming_the_cause() {
    #[derive(Debug, Deserialize)]
    #[expect(dead_code, reason = "only the error is checked")]
    struct Plan {
        #[serde(flatten)]
        steps: BTreeMap<String, Step>,
    }
    let error = read::<Plan>("startup { timeout 0s }").unwrap_err();
    assert!(error.ends_with("| #[serde(flatten)] reads values without their Kugi types, so give this block a field of its own"), "{error}");
}

// A setting may take a word or a value: the word reads into a unit
// variant, and any other value into the variant named after its type.
#[test]
fn values_read_into_the_variant_named_for_their_type() {
    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(rename_all = "kebab-case")]
    enum Fill {
        Auto,
        Color(Color),
    }
    #[derive(Debug, Deserialize, PartialEq)]
    enum Timeout {
        Never,
        Duration(Duration),
        Float(f64),
    }
    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(rename_all = "kebab-case")]
    struct Settings {
        a: Fill,
        b: Fill,
        c: Timeout,
        d: Timeout,
    }
    let settings: Settings = read("a auto\nb #88c0d0\nc 5m\nd 2").unwrap();
    assert_eq!(settings.a, Fill::Auto);
    assert_eq!(
        settings.b,
        Fill::Color(Color {
            red: 0x88,
            green: 0xc0,
            blue: 0xd0,
            alpha: 0xff
        })
    );
    assert_eq!(settings.c, Timeout::Duration(Duration::from_secs(300)));
    assert_eq!(settings.d, Timeout::Float(2.0));
    // A type with no variant of its own is refused at its line.
    assert_eq!(
        read::<Settings>("a auto\nb 5m\nc never\nd never").unwrap_err(),
        "bad-value 3: b must be one of auto or color, but it is a duration | an enum takes a duration through a variant named Duration",
    );
}
