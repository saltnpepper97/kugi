use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::syntax::{Document, Element, Entry, NodeKind};
use crate::{Code, Error, Position, Sources, parse};

fn parse_ok(text: &str) -> Document {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    parse(&sources, file).unwrap()
}

fn parse_err(text: &str) -> (Error, Position) {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    let error = parse(&sources, file).expect_err(text);
    let at = sources.position(error.primary.span);
    (error, at)
}

/// Asserts that each case fails with `code` at its line and column.
fn assert_errors(code: Code, cases: &[(&str, usize, usize)]) {
    for &(text, line, column) in cases {
        let (error, at) = parse_err(text);
        assert_eq!(error.code, code, "{text:?}");
        assert_eq!(at, Position { line, column }, "{text:?}");
    }
}

/// The statements of `entries` as text, without spans or comments:
/// `key "label" value`, with blocks in braces and `; ` between entries.
fn shape(entries: &[Entry]) -> String {
    let mut out = Vec::new();
    for entry in entries {
        let Entry::Statement(statement) = entry else { continue };
        let mut text = String::new();
        if statement.off.is_some() {
            text += "-- ";
        }
        text += &statement.key.name;
        if let Some(label) = &statement.label {
            text += &format!(" {:?}", label.text);
        }
        if statement.append.is_some() {
            text += " +";
        }
        text += &format!(" {}", node(&statement.value.kind));
        out.push(text);
    }
    out.join("; ")
}

fn node(kind: &NodeKind) -> String {
    match kind {
        NodeKind::Scalar(value) => format!("{value:?}"),
        NodeKind::Block(entries) => format!("{{{}}}", shape(entries)),
        NodeKind::List(elements) => {
            let values: Vec<String> = elements
                .iter()
                .filter_map(|element| match element {
                    Element::Item(item) => {
                        let off = if item.off.is_some() { "-- " } else { "" };
                        Some(format!("{off}{}", node(&item.value.kind)))
                    }
                    Element::Comment(_) => None,
                })
                .collect();
            format!("[{}]", values.join(", "))
        }
    }
}

fn parse_shape(text: &str) -> String {
    shape(&parse_ok(text).entries)
}

#[test]
fn top_level_settings_are_one_per_line() {
    assert_eq!(
        parse_shape("// idle\nmonitor-media true\n\ndebounce 5s // wait\nmessage \"hi\"\n"),
        r#"monitor-media Boolean(true); debounce Duration(5000); message String("hi")"#,
    );
}

#[test]
fn malformed_settings_are_syntax_errors() {
    assert_errors(
        Code::Syntax,
        &[
            ("debounce\n", 1, 1),        // no value
            ("debounce // soon", 1, 1),  // no value before the comment
            ("a 1, b 2", 1, 4),          // top level uses new lines
            ("bind\"Super+q\" close", 1, 1), // no space before the value
            ("debounce 5s 10s", 1, 13),  // two values
            ("timeout +5", 1, 9),        // leading +
            ("5s", 1, 1),                // no key
        ],
    );
}

// A block means the same on one line or many.
#[test]
fn blocks_nest_on_one_line_or_many() {
    let one_line = parse_shape("lock-screen { timeout 5m, notify { before 10s, }, }");
    let many = parse_shape("lock-screen {\n  timeout 5m\n  // soon\n  notify {\n    before 10s\n  }\n}");
    assert_eq!(one_line, "lock-screen {timeout Duration(300000); notify {before Duration(10000)}}");
    assert_eq!(one_line, many);
    assert_eq!(parse_shape("empty {}"), "empty {}");
}

// After a key and a quoted string, a value on the same line makes the
// string a label.
#[test]
fn a_string_followed_by_a_value_is_a_label() {
    assert_eq!(
        parse_shape("bind \"Super+q\" close\nprofile 'gaming' { debounce 1s }\nmessage \"hi\""),
        r#"bind "Super+q" Choice("close"); profile "gaming" {debounce Duration(1000)}; message String("hi")"#,
    );
}

#[test]
fn malformed_blocks_are_syntax_errors() {
    assert_errors(
        Code::Syntax,
        &[
            ("a { b 1,, }", 1, 9),     // two commas
            ("a { , }", 1, 5),         // comma with no entry
            ("a { b 1 c 2 }", 1, 9),   // no separator
            ("a { b 1", 1, 3),         // not closed
            ("a {\n  b 1\n", 1, 3),   // not closed at the end of the file
            ("bind \"x\"close", 1, 6), // no space after the label
            ("a { b }", 1, 5),         // b has no value
        ],
    );
}

#[test]
fn lists_hold_values_on_one_line_or_many() {
    let one_line = parse_shape("apps [\"mpv\", 'vlc', [1, 2.5], { a 1 },]");
    let many = parse_shape("apps [\n  \"mpv\" // player\n  'vlc'\n  [1, 2.5]\n  { a 1 }\n]");
    assert_eq!(
        one_line,
        r#"apps [String("mpv"), String("vlc"), [Integer(1), Float(2.5)], {a Integer(1)}]"#,
    );
    assert_eq!(one_line, many);
    assert_eq!(parse_shape("apps []"), "apps []");
}

#[test]
fn plus_and_a_list_appends() {
    assert_eq!(parse_shape("apps + [\"zoom\"]"), r#"apps + [String("zoom")]"#);
    assert_eq!(parse_shape("apps+[\"zoom\"]"), r#"apps + [String("zoom")]"#);
}

#[test]
fn plus_without_a_list_is_append_not_list() {
    assert_errors(Code::AppendNotList, &[("apps + \"zoom\"", 1, 8), ("apps + 5", 1, 8), ("apps +", 1, 6)]);
}

#[test]
fn malformed_lists_are_syntax_errors() {
    assert_errors(
        Code::Syntax,
        &[
            ("apps [1 2]", 1, 9),     // no separator
            ("apps [1,, 2]", 1, 9),   // two commas
            ("apps [1, 2", 1, 6),     // not closed
            ("apps [+5]", 1, 7),      // leading +
            ("apps [a 1]", 1, 9),     // a setting is not a value
        ],
    );
}

// The spec's own example: an alternative value beside the live one, and
// a whole block switched off from its opening line.
#[test]
fn double_dash_switches_off_settings_blocks_and_items() {
    let text = "dpms {\n  timeout 6m\n  -- timeout 10m // later\n}\n\n-- suspend {\n  timeout 30m\n}\napps [\n  \"mpv\",\n  -- \"vlc\",\n]";
    assert_eq!(
        parse_shape(text),
        r#"dpms {timeout Duration(360000); -- timeout Duration(600000)}; -- suspend {timeout Duration(1800000)}; apps [String("mpv"), -- String("vlc")]"#,
    );
}

#[test]
fn double_dash_must_own_its_line() {
    assert_errors(
        Code::Syntax,
        &[
            ("a { -- b 1 }", 1, 5),          // not first on its line
            ("apps [1, -- 2]", 1, 10),       // not first on its line
            ("--timeout 5m", 1, 1),          // no space after it
            ("a {\n  -- b 1, c 2\n}", 2, 11), // does not end its line
            ("-- a { b 1 } c", 1, 14),       // does not end its line
        ],
    );
}
