use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::MemoryFiles;
use crate::{Code, Config, Data, Error, Item, Options, Sources, Table, load};

/// Loads the files in order, each including the next at its end, the way
/// layered files load. Each file gets its version line written for it.
fn layered(texts: &[&str]) -> Result<Config, Error> {
    let mut files = MemoryFiles::default();
    for (index, text) in texts.iter().enumerate() {
        let next = if index + 1 < texts.len() { format!("\n:: include \"{}.kugi\"", index + 1) } else { String::new() };
        files = files.with(&format!("/{index}.kugi"), &format!(":: version 1\n{text}{next}"));
    }
    let mut sources = Sources::new();
    Ok(load(&mut sources, &files, "/0.kugi", &Options::default())?.config)
}

/// The config as compact text: `key: value` joined by `, `, blocks in
/// braces and labeled entries in angle brackets.
fn render(config: &Config) -> String {
    table(&config.settings)
}

fn table(table: &Table) -> String {
    let entries: Vec<String> = table.iter().map(|(key, item)| format!("{key}: {}", item_text(item))).collect();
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
    layered(files).unwrap_err().code
}

// The app never sees switched-off config.
#[test]
fn one_file_becomes_one_tree_without_switched_off_config() {
    assert_eq!(
        layered_text(&["debounce 5s\n-- suspend { timeout 30m }\nlock {\n  timeout 5m\n  -- notify 1\n}\napps [\n  \"mpv\"\n  -- \"vlc\"\n]\nbind \"q\" close\nprofile \"gaming\" { debounce 1s }"]),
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
    assert_eq!(layered_text(&["a 1\nb 2", "c 3\na 4"]), "a: Integer(4), b: Integer(2), c: Integer(3)");
}

#[test]
fn plus_adds_to_the_earlier_list() {
    assert_eq!(
        layered_text(&["apps [\"mpv\"]\nlock { apps [1] }", "apps + [\"zoom\"]\nlock { apps + [2] }\nnew + [\"x\"]"]),
        r#"apps: [String("mpv"), String("zoom")], lock: {apps: [Integer(1), Integer(2)]}, new: [String("x")]"#,
    );
    assert_eq!(layered_error(&["apps \"mpv\"", "apps + [\"zoom\"]"]), Code::AppendNotList);
    assert_eq!(layered_error(&["lock { a 1 }", "lock + [1]"]), Code::AppendNotList);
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
