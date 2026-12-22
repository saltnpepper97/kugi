use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::MemoryFiles;
use crate::{Code, Config, Data, Error, Item, Options, Repeatable, Table, load};

/// Loads the files in order, each including the next at its end, the way
/// layered files load. Each file gets its version line written for it.
fn layered(texts: &[&str]) -> Result<Config, Error> {
    layered_repeating(texts, Repeatable::default())
}

/// Loads layered files, as [`layered`] does, with these keys repeatable.
fn layered_repeating(texts: &[&str], repeatable: Repeatable) -> Result<Config, Error> {
    let mut files = MemoryFiles::default();
    for (index, text) in texts.iter().enumerate() {
        let next = if index + 1 < texts.len() {
            format!("\n:: include \"{}.kugi\"", index + 1)
        } else {
            String::new()
        };
        files = files.with(
            &format!("/{index}.kugi"),
            &format!(":: version 1\n{text}{next}"),
        );
    }
    let options = Options {
        repeatable,
        ..Options::default()
    };
    load(&files, "/0.kugi", &options)
        .map(|loaded| loaded.config)
        .map_err(|failed| failed.error)
}

/// The config as compact text: `key: value` joined by `, `, blocks in
/// braces and labeled entries in angle brackets.
fn render(config: &Config) -> String {
    table(&config.settings)
}

fn table(table: &Table) -> String {
    let entries: Vec<String> = table
        .iter()
        .map(|(key, item)| format!("{key}: {}", item_text(item)))
        .collect();
    entries.join(", ")
}

fn item_text(item: &Item) -> String {
    match &item.data {
        Data::Value(value) => format!("{value:?}"),
        Data::List(items) => {
            let items: Vec<String> = items.iter().map(item_text).collect();
            format!("[{}]", items.join(", "))
        }
        Data::Block(inner) => format!("{{{}}}", table(inner)),
        Data::Labeled(inner) => format!("<{}>", table(inner)),
    }
}

fn layered_text(files: &[&str]) -> String {
    render(&layered(files).unwrap())
}

fn layered_error(files: &[&str]) -> Code {
    layered(files).unwrap_err().code()
}

// The app never sees switched-off config.
#[test]
fn one_file_becomes_one_tree_without_switched_off_config() {
    assert_eq!(
        layered_text(&[
            "debounce 5s\n-- suspend { timeout 30m }\nlock {\n  timeout 5m\n  -- notify 1\n}\napps [\n  \"mpv\"\n  -- \"vlc\"\n]\nbind \"q\" close\nprofile \"gaming\" { debounce 1s }"
        ]),
        r#"debounce: Duration(5000), lock: {timeout: Duration(300000)}, apps: [String("mpv")], bind: <q: Choice("close")>, profile: <gaming: {debounce: Duration(1000)}>"#,
    );
}

// Later files win: values and lists are replaced, blocks merge key by
// key and labeled entries label by label.
#[test]
fn later_files_override_earlier_ones() {
    let defaults = "debounce 5s\napps [\"mpv\"]\nlock { timeout 5m, command \"lock\" }\nprofile \"gaming\" { debounce 1s }";
    let user = "debounce 1s\napps [\"vlc\"]\nlock { timeout 1m }\nprofile \"gaming\" { inhibit true }\nprofile \"work\" { debounce 9s }";
    assert_eq!(
        layered_text(&[defaults, user]),
        r#"debounce: Duration(1000), apps: [String("vlc")], lock: {timeout: Duration(60000), command: String("lock")}, profile: <gaming: {debounce: Duration(1000), inhibit: Boolean(true)}, work: {debounce: Duration(9000)}>"#,
    );
}

// A key keeps the position where it first appeared; new keys go last.
#[test]
fn keys_keep_their_first_position() {
    assert_eq!(
        layered_text(&["a 1\nb 2", "c 3\na 4"]),
        "a: Integer(4), b: Integer(2), c: Integer(3)"
    );
}

// Repeatable keys are found through labels and lists of blocks, and
// their items are plain values, never lists.
#[test]
fn repeatable_keys_add_wherever_they_sit() {
    let repeatable = || Repeatable::new(["profile.apps", "rule.once"]);
    let config = layered_repeating(
        &[
            "profile \"g\" { apps \"steam\" }\nrule [{ once 1, once [2] }]",
            "profile \"g\" { apps \"lutris\" }",
        ],
        repeatable(),
    );
    assert_eq!(
        render(&config.unwrap()),
        r#"profile: <g: {apps: [String("steam"), String("lutris")]}>, rule: [{once: [Integer(1), Integer(2)]}]"#,
    );
    let nested = layered_repeating(&["profile \"g\" { apps [[\"a\"]] }"], repeatable());
    assert_eq!(nested.unwrap_err().code(), Code::ShapeChange);
}

// A key guessed repeatable in a later file adds to a value an earlier
// file set once.
#[test]
fn guessed_keys_keep_the_earlier_value() {
    let guess = Repeatable {
        guess: true,
        ..Repeatable::default()
    };
    let config = layered_repeating(&["apps \"mpv\"", "apps \"vlc\"\napps \"zoom\""], guess);
    assert_eq!(
        render(&config.unwrap()),
        r#"apps: [String("mpv"), String("vlc"), String("zoom")]"#,
    );
}

// A later file can change a value, but not its shape.
#[test]
fn later_files_cant_change_a_shape() {
    for files in [
        ["lock { timeout 5m }", "lock \"swaylock\""],
        ["lock \"swaylock\"", "lock { timeout 5m }"],
        ["bind \"q\" close", "bind close"],
        ["bind close", "bind \"q\" close"],
        ["profile \"g\" { a 1 }", "profile \"g\" 5"],
    ] {
        assert_eq!(layered_error(&files), Code::ShapeChange, "{files:?}");
    }
    // A list may replace a value and the reverse: neither is a block.
    layered(&["apps \"mpv\"", "apps [\"vlc\"]"]).unwrap();
}

fn json(text: &str) -> String {
    layered(&[text]).unwrap().to_json()
}

/// A single setting's value as JSON.
fn json_value(value: &str) -> String {
    let json = json(&format!("a {value}"));
    String::from(
        json.trim()
            .strip_prefix("{\n  \"a\": ")
            .unwrap()
            .strip_suffix("\n}")
            .unwrap(),
    )
}

// The spec's mapping table, one row at a time.
#[test]
fn values_map_to_json_the_same_way_everywhere() {
    for (kugi, json) in [
        ("\"text\"", "\"text\""),
        ("'C:\\raw'", "\"C:\\\\raw\""),
        ("close", "\"close\""),
        ("9223372036854775807", "9223372036854775807"),
        ("0x10", "16"),
        ("-5", "-5"),
        ("1.5", "1.5"),
        ("2.0", "2.0"),
        ("-0.0", "-0.0"),
        ("123456789012345678901234.0", "1.2345678901234569e23"),
        ("0.1", "0.1"),
        ("true", "true"),
        ("1h30m", "5400000"),
        ("250ms", "250"),
        ("2KiB", "2048"),
        ("80%", "0.8"),
        ("#88C0D0", "\"#88c0d0ff\""),
        ("#88c0d080", "\"#88c0d080\""),
    ] {
        assert_eq!(json_value(kugi), json, "{kugi}");
    }
}

// Lists are arrays, blocks objects and labeled entries objects keyed by
// label, in the order keys first appeared.
#[test]
fn blocks_lists_and_labels_become_json_objects_and_arrays() {
    assert_eq!(
        json(
            "border { width 2, active #88c0d0 }\nbind \"Super+q\" close\nbind \"Super+Return\" { spawn \"foot\" }\napps [\"mpv\", \"zoom\"]\nempty []\nnone {}"
        ),
        r##"{
  "border": {
    "width": 2,
    "active": "#88c0d0ff"
  },
  "bind": {
    "Super+q": "close",
    "Super+Return": {
      "spawn": "foot"
    }
  },
  "apps": [
    "mpv",
    "zoom"
  ],
  "empty": [],
  "none": {}
}
"##,
    );
    assert_eq!(layered(&[""]).unwrap().to_json(), "{}\n");
}

#[test]
fn json_strings_escape_what_json_needs() {
    assert_eq!(
        json_value(r#""say \"hi\"\n\ttab \\ \u{1} \u{7f} é""#),
        r#""say \"hi\"\n\ttab \\ \u0001 \u007f é""#
    );
    assert_eq!(
        json("bind \"a\\\"b\" close"),
        "{\n  \"bind\": {\n    \"a\\\"b\": \"close\"\n  }\n}\n"
    );
}

fn get(text: &str, path: &str) -> Result<String, String> {
    let config = layered(&[text]).unwrap();
    config
        .get(path)
        .map(|item| format!("{:?}", item.data))
        .map_err(|error| format!("{error}"))
}

// The tree says which parts are labels, so labels need quotes only when
// they hold dots, spaces or quotes.
#[test]
fn paths_name_one_value() {
    let text = "lock-screen { timeout 5m }\nprofile \"gaming\" { debounce 1s }\nbind \"Super+q\" close\nbind \"Super + Return\" { spawn \"foot\" }\noutput \"HDMI-A.1\" { scale 1.5 }";
    for (path, value) in [
        ("lock-screen.timeout", "Value(Duration(300000))"),
        ("profile.gaming.debounce", "Value(Duration(1000))"),
        ("profile.\"gaming\".debounce", "Value(Duration(1000))"),
        ("bind.Super+q", "Value(Choice(\"close\"))"),
        ("bind.\"Super + Return\".spawn", "Value(String(\"foot\"))"),
        ("output.\"HDMI-A.1\".scale", "Value(Float(1.5))"),
    ] {
        assert_eq!(get(text, path), Ok(String::from(value)), "{path}");
    }
    assert!(get(text, "lock-screen").unwrap().starts_with("Block"));
}

#[test]
fn paths_that_name_nothing_say_why() {
    let text =
        "lock { timeout 5m }\nprofile \"gaming\" { debounce 1s }\nprofile \"a b\" { debounce 2s }";
    for (path, message) in [
        ("lock.command", "lock.command is not set"),
        (
            "profile.work.debounce",
            "profile.work is not set\n  = hint: the labels under profile are gaming and \"a b\"",
        ),
        (
            "lock.\"timeout\"",
            "lock is not labeled, so write lock.timeout",
        ),
        (
            "lock.timeout.more",
            "lock.timeout is a value, so nothing is inside it",
        ),
        (
            "\"gaming\"",
            "a path starts with a key, not the label \"gaming\"",
        ),
        ("lock..timeout", "lock..timeout has an empty part"),
        ("Lock", "Lock is not a key; keys are lowercase kebab-case"),
        (
            "profile.a b",
            "a b needs quotes around it\n  = hint: quote a part with spaces, like bind.\"Super + q\"",
        ),
        (
            "profile.\"gaming",
            "profile.\"gaming has a part without its closing \"",
        ),
        (
            "profile.\"gaming\"x",
            "profile.\"gaming\"x needs a . after each quoted part",
        ),
    ] {
        assert_eq!(get(text, path), Err(String::from(message)), "{path}");
    }
}
