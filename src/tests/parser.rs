use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::parser::syntax::{DirectiveKind, Document, Element, Entry, NodeKind};
use crate::parser::{Parsed, parse};
use crate::{Code, Error, Limits, Position, Repeatable, Sources};

/// The version line the helpers write above each test's text. Lines in
/// expected positions count from the text given, not from this line.
const VERSION_LINE: &str = ":: version 1\n";

fn parse_ok(text: &str) -> Document {
    parse_exact_ok(&format!("{VERSION_LINE}{text}"))
}

fn parse_err(text: &str) -> (Error, Position) {
    let (error, at) = parse_exact_err(&format!("{VERSION_LINE}{text}"));
    (
        error,
        Position {
            line: at.line - 1,
            ..at
        },
    )
}

/// Parses `text` exactly as given, with no version line added.
fn parse_exact_ok(text: &str) -> Document {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    parse(&sources, file, &Limits::default(), &Repeatable::default())
        .unwrap()
        .document
}

/// Parses `text` below a version line, with these keys repeatable.
fn parse_repeating(text: &str, repeatable: &Repeatable) -> Result<Parsed, Error> {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", format!("{VERSION_LINE}{text}"));
    parse(&sources, file, &Limits::default(), repeatable)
}

/// The codes and positions of the warnings in `text`, which must parse.
fn warnings(text: &str) -> Vec<(Code, Position)> {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", format!("{VERSION_LINE}{text}"));
    let parsed = parse(&sources, file, &Limits::default(), &Repeatable::default()).unwrap();
    parsed
        .warnings
        .iter()
        .map(|warning| {
            assert_eq!(warning.severity(), crate::Severity::Warning);
            let at = sources.position(warning.primary().span);
            (
                warning.code(),
                Position {
                    line: at.line - 1,
                    ..at
                },
            )
        })
        .collect()
}

fn parse_exact_err(text: &str) -> (Error, Position) {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", text);
    let error = parse(&sources, file, &Limits::default(), &Repeatable::default()).expect_err(text);
    let at = sources.position(error.primary().span);
    (error, at)
}

/// Asserts that each case fails with `code` at its line and column.
fn assert_errors(code: Code, cases: &[(&str, usize, usize)]) {
    for &(text, line, column) in cases {
        let (error, at) = parse_err(text);
        assert_eq!(error.code(), code, "{text:?}");
        assert_eq!(at, Position { line, column }, "{text:?}");
    }
}

/// The statements of `entries` as text, without spans or comments:
/// `key "label" value`, with blocks in braces and `; ` between entries.
fn shape(entries: &[Entry]) -> String {
    let mut out = Vec::new();
    for entry in entries {
        let Entry::Statement(statement) = entry else {
            continue;
        };
        let mut text = String::new();
        if statement.off.is_some() {
            text += "! ";
        }
        text += &statement.key.name;
        if let Some(label) = &statement.label {
            text += &format!(" {:?}", label.text);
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
                        let off = if item.off.is_some() { "! " } else { "" };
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
            ("debounce\n", 1, 1),            // no value
            ("debounce // soon", 1, 1),      // no value before the comment
            ("a 1, b 2", 1, 4),              // top level uses new lines
            ("bind\"Super+q\" close", 1, 1), // no space before the value
            ("debounce 5s 10s", 1, 13),      // two values
            ("timeout +5", 1, 9),            // leading +
            ("5s", 1, 1),                    // no key
        ],
    );
}

// A block means the same on one line or many.
#[test]
fn blocks_nest_on_one_line_or_many() {
    let one_line = parse_shape("lock-screen { timeout 5m, notify { before 10s, }, }");
    let many =
        parse_shape("lock-screen {\n  timeout 5m\n  // soon\n  notify {\n    before 10s\n  }\n}");
    assert_eq!(
        one_line,
        "lock-screen {timeout Duration(300000); notify {before Duration(10000)}}"
    );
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
            ("a {\n  b 1\n", 1, 3),    // not closed at the end of the file
            ("bind \"x\"close", 1, 6), // no space after the label
            ("a { b }", 1, 5),         // b has no value
        ],
    );
}

#[test]
fn lists_hold_values_on_one_line_or_many() {
    let one_line = parse_shape("apps [\"mpv\", 'vlc',]\nnested [[1, 2.5], []]\nblocks [{ a 1 }]");
    let many = parse_shape(
        "apps [\n  \"mpv\" // player\n  'vlc'\n]\nnested [\n  [1, 2.5]\n  []\n]\nblocks [\n  { a 1 }\n]",
    );
    assert_eq!(
        one_line,
        r#"apps [String("mpv"), String("vlc")]; nested [[Integer(1), Float(2.5)], []]; blocks [{a Integer(1)}]"#,
    );
    assert_eq!(one_line, many);
    assert_eq!(parse_shape("apps []"), "apps []");
}

// -- is a comment in Lua and SQL, so Kugi has no --. The hint names
// both ways people mean it.
#[test]
fn double_dash_is_not_kugi() {
    let (error, _) = parse_err("-- pause idle timers");
    assert_eq!(error.code(), Code::Syntax);
    assert_eq!(
        error.hint(),
        Some("comments start with //, and ! switches config off")
    );
}

// Kugi has no +. The hint says what to do instead, which depends on
// whether the key may repeat.
#[test]
fn plus_is_a_syntax_error() {
    assert_errors(
        Code::Syntax,
        &[
            ("apps + [\"zoom\"]", 1, 6),
            ("apps+[\"zoom\"]", 1, 5),
            ("apps +", 1, 6),
        ],
    );
    let hint = |repeatable: &Repeatable| {
        let error = parse_repeating("apps + [\"zoom\"]", repeatable).unwrap_err();
        String::from(error.hint().unwrap())
    };
    assert_eq!(hint(&Repeatable::new(["apps"])), "repeat the key instead");
    assert_eq!(hint(&Repeatable::default()), "this list can't be added to");
    let guess = Repeatable {
        guess: true,
        ..Repeatable::default()
    };
    assert_eq!(
        hint(&guess),
        "repeat the key instead, if the app lets it repeat"
    );
}

// A repeatable key may repeat in its block, named by its path of keys
// with labels left out. It can't be labeled.
#[test]
fn repeatable_keys_repeat_unlabeled() {
    let repeatable = Repeatable::new(["profile.apps"]);
    let text = "profile \"gaming\" {\n  apps \"steam\"\n  apps [\"lutris\"]\n}";
    assert!(parse_repeating(text, &repeatable).is_ok());
    // The same name elsewhere stays strict.
    let strict = parse_repeating("apps \"a\"\napps \"b\"", &repeatable).unwrap_err();
    assert_eq!(strict.code(), Code::DuplicateKey);

    let labeled = parse_repeating("profile \"g\" { apps \"x\" \"y\" }", &repeatable);
    assert_eq!(labeled.unwrap_err().code(), Code::ShapeChange);
    // Switched off, the same problem is a warning.
    let off = parse_repeating("profile \"g\" {\n  ! apps \"x\" \"y\"\n}", &repeatable).unwrap();
    assert_eq!(off.warnings[0].code(), Code::ShapeChange);
}

// Tools that don't know the app guess: a plain key written twice is a
// warning, and the parser reports it as repeatable. A repeated label
// can't repeat, and a repeated block is usually a mistake, so both stay
// errors.
#[test]
fn guessing_allows_keys_that_could_repeat() {
    let guess = Repeatable {
        guess: true,
        ..Repeatable::default()
    };
    let parsed = parse_repeating("a { apps \"x\"\n apps [\"y\"] }", &guess).unwrap();
    assert_eq!(parsed.guessed, ["a.apps"]);
    assert_eq!(parsed.warnings[0].code(), Code::DuplicateKey);
    for text in ["dpms { }\ndpms { }", "p \"x\" 1\np \"x\" 2"] {
        let error = parse_repeating(text, &guess).unwrap_err();
        assert_eq!(error.code(), Code::DuplicateKey, "{text:?}");
    }
}

#[test]
fn malformed_lists_are_syntax_errors() {
    assert_errors(
        Code::Syntax,
        &[
            ("apps [1 2]", 1, 9),   // no separator
            ("apps [1,, 2]", 1, 9), // two commas
            ("apps [1, 2", 1, 6),   // not closed
            ("apps [+5]", 1, 7),    // leading +
            ("apps [a 1]", 1, 9),   // a setting is not a value
        ],
    );
}

// The spec's own example: an alternative value beside the live one, and
// a whole block switched off from its opening line.
#[test]
fn double_dash_switches_off_settings_blocks_and_items() {
    let text = "dpms {\n  timeout 6m\n  ! timeout 10m // later\n}\n\n! suspend {\n  timeout 30m\n}\napps [\n  \"mpv\",\n  ! \"vlc\",\n]";
    assert_eq!(
        parse_shape(text),
        r#"dpms {timeout Duration(360000); ! timeout Duration(600000)}; ! suspend {timeout Duration(1800000)}; apps [String("mpv"), ! String("vlc")]"#,
    );
}

#[test]
fn the_off_mark_must_own_its_line() {
    assert_errors(
        Code::Syntax,
        &[
            ("a { ! b 1 }", 1, 5),           // not first on its line
            ("apps [1, ! 2]", 1, 10),        // not first on its line
            ("!timeout 5m", 1, 1),           // no space after it
            ("a {\n  ! b 1, c 2\n}", 2, 10), // does not end its line
            ("! a { b 1 } c", 1, 13),        // does not end its line
        ],
    );
}

#[test]
fn directives_are_read_at_the_top_level() {
    let document = parse_ok(
        ":: schema \"stasis\" 2\n:: include \"/usr/share/stasis/defaults.kugi\"\n:: include? \"conf.d/*.kugi\"\n! :: include \"old.kugi\"\n:: defines \"stasis\" 2",
    );
    let directives: Vec<(bool, String)> = document
        .entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Directive(directive) => {
                Some((directive.off.is_some(), describe(&directive.kind)))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        directives,
        [
            (false, String::from("Version(1)")),
            (
                false,
                String::from("Schema { name: \"stasis\", version: 2 }")
            ),
            (
                false,
                String::from("include /usr/share/stasis/defaults.kugi")
            ),
            (false, String::from("include? conf.d/*.kugi")),
            (true, String::from("include old.kugi")),
            (
                false,
                String::from("Defines { name: \"stasis\", version: 2 }")
            ),
        ],
    );
}

/// A directive as short text, leaving out the include path's span.
fn describe(kind: &DirectiveKind) -> String {
    match kind {
        DirectiveKind::Include { path, optional, .. } => {
            format!("include{} {path}", if *optional { "?" } else { "" })
        }
        other => format!("{other:?}"),
    }
}

#[test]
fn unknown_directives_are_errors() {
    assert_errors(
        Code::UnknownDirective,
        &[(":: import \"x.kugi\"", 1, 4), (":: includes \"x\"", 1, 4)],
    );
}

#[test]
fn malformed_directives_are_syntax_errors() {
    assert_errors(
        Code::Syntax,
        &[
            ("a {\n  :: include \"x\"\n}", 2, 3), // not at the top level
            (":: include ? \"x\"", 1, 12),        // ? must touch include
            (":: include 'x'", 1, 12),            // paths are basic strings
            (":: include", 1, 11),                // no path
            (":: schema \"stasis\"", 1, 19),      // no schema version
            ("::include \"x\"", 1, 3),            // no space after ::
        ],
    );
}

// The version line is required, comes first, appears once, can't be
// switched off and must name a supported version.
#[test]
fn version_line_rules_are_bad_version_errors() {
    let cases = [
        ("", 1, 1),                           // missing
        ("// only a comment\n", 1, 1),        // missing
        ("debounce 5s\n:: version 1", 1, 1),  // not first
        (":: version 1\n:: version 1", 2, 1), // repeated
        (":: version 2", 1, 1),               // unsupported
        ("! :: version 1", 1, 1),             // switched off
    ];
    for (text, line, column) in cases {
        let (error, at) = parse_exact_err(text);
        assert_eq!(error.code(), Code::BadVersion, "{text:?}");
        assert_eq!(at, Position { line, column }, "{text:?}");
    }
    // Comments and blank lines may come before it.
    parse_exact_ok("// stasis config\n\n:: version 1 // language\n");
}

/// Each entry's comments as text: `before | name | after` for owned
/// comments, and `alone: text` for comments that stand alone.
fn ownership(text: &str, entries: &[Entry]) -> Vec<String> {
    use crate::parser::syntax::Comments;
    let slice = |span: crate::Span| &text[span.start..span.end];
    let owned = |comments: &Comments, name: &str| {
        let before: Vec<&str> = comments.before.iter().map(|&span| slice(span)).collect();
        let after = comments.after.map_or("", |span| slice(span));
        format!("{} | {name} | {after}", before.join(" "))
    };
    let mut out = Vec::new();
    for entry in entries {
        match entry {
            Entry::Comment(span) => out.push(format!("alone: {}", slice(*span))),
            Entry::Directive(directive) => out.push(owned(&directive.comments, "::")),
            Entry::Statement(statement) => {
                out.push(owned(&statement.comments, &statement.key.name));
                match &statement.value.kind {
                    NodeKind::Block(inner) => out.extend(ownership(text, inner)),
                    NodeKind::List(elements) => {
                        for element in elements {
                            match element {
                                Element::Comment(span) => {
                                    out.push(format!("alone: {}", slice(*span)))
                                }
                                Element::Item(item) => out.push(owned(&item.comments, "item")),
                            }
                        }
                    }
                    NodeKind::Scalar(_) => {}
                }
            }
        }
    }
    out
}

// A comment directly above an entry or at the end of its line belongs to
// it. A comment followed by a blank line, or by nothing, stands alone.
#[test]
fn comments_belong_to_the_entry_they_touch() {
    let text = "// stasis\n\n// language\n:: version 1 // v1\n\n// about debounce\n// in ms\ndebounce 5s // five\nlock-screen { // locking\n  timeout 5m, // inner\n  // end of block\n}\napps [\n  // first app\n  \"mpv\", // player\n\n  // spare\n\n]\n// trailing\n";
    assert_eq!(
        ownership(text, &parse_exact_ok(text).entries),
        [
            "alone: // stasis",
            "// language | :: | // v1",
            "// about debounce // in ms | debounce | // five",
            " | lock-screen | ",
            "// locking | timeout | // inner",
            "alone: // end of block",
            " | apps | ",
            "// first app | item | // player",
            "alone: // spare",
            "alone: // trailing",
        ],
    );
}

#[test]
fn a_key_appears_once_per_block() {
    assert_errors(
        Code::DuplicateKey,
        &[
            ("dpms { timeout 5m }\ndpms { timeout 6m }", 2, 1),
            ("a {\n  b 1\n  b 2\n}", 3, 3),
            ("profile \"x\" { }\nprofile \"x\" { }", 2, 1),
        ],
    );
    // The same key in different blocks, and different labels, are fine.
    parse_ok("a { x 1 }\nb { x 1 }\nprofile \"x\" { }\nprofile \"y\" { }");
}

// The error names both places, like the spec's example.
#[test]
fn duplicate_key_points_at_both_definitions() {
    let (error, _) = parse_err("dpms { }\ndpms { }");
    assert_eq!(error.message(), "dpms is defined twice");
    assert_eq!(error.related().len(), 1);
    assert_eq!(error.hint(), Some("merge them, or switch one off with !"));
}

#[test]
fn a_key_is_always_or_never_labeled() {
    assert_errors(
        Code::MixedLabels,
        &[("bind \"Super+q\" close\nbind close", 2, 1)],
    );
}

// Integers and floats may mix, and an empty list fits any type.
#[test]
fn list_items_share_one_type() {
    parse_ok("a [1, 2.5, -3]\nb []\nc [[1], [\"x\"]]\nd [{ x 1 }, { y 2 }]");
    assert_errors(
        Code::MixedList,
        &[
            ("a [\"mpv\", 5]", 1, 11),
            ("a [\n  5m\n  80%\n]", 3, 3),
            ("a [[1], { b 1 }]", 1, 9),
        ],
    );
}

// A switched-off setting sits beside a live one without clashing.
#[test]
fn switched_off_settings_dont_count() {
    parse_ok("dpms {\n  timeout 6m\n  ! timeout 10m\n}\napps [\"mpv\"]\n! apps [\"vlc\"]");
}

// Problems among switched-off config are warnings, so they never stop a
// file from loading.
#[test]
fn problems_inside_switched_off_config_are_warnings() {
    let at = |line, column| Position { line, column };
    assert_eq!(warnings("! a 1\n! a 2"), [(Code::DuplicateKey, at(2, 3))],);
    assert_eq!(
        warnings("! dpms {\n  timeout 1m\n  timeout 2m\n}"),
        [(Code::DuplicateKey, at(3, 3))],
    );
    assert_eq!(
        warnings("apps [\n  \"mpv\"\n  ! 5\n]\n! nums [1, \"x\"]"),
        [(Code::MixedList, at(3, 5)), (Code::MixedList, at(5, 12))],
    );
    assert_eq!(
        warnings("bind \"q\" close\n! bind close"),
        [(Code::MixedLabels, at(2, 3))],
    );
}

// Value mistakes stay errors even when switched off: switched-off config
// must still be valid text so it can be switched back on.
#[test]
fn value_mistakes_in_switched_off_config_are_still_errors() {
    assert_errors(Code::BadUnit, &[("! timeout 5M", 1, 12)]);
    assert_errors(Code::Syntax, &[("! dpms {\n  timeout\n}", 2, 3)]);
}

// The first error in the file is the one reported: a duplicate key is
// caught at the key, before a mistake later inside its block.
#[test]
fn errors_are_reported_in_file_order() {
    assert_errors(
        Code::DuplicateKey,
        &[("dpms { }\ndpms {\n  timeout 5M\n}", 2, 1)],
    );
    let (error, at) = parse_exact_err("dpms {\n  timeout 5M\n}");
    assert_eq!(
        (error.code(), at),
        (Code::BadVersion, Position { line: 1, column: 1 })
    );

    // A stray character later in the file doesn't jump the queue, and
    // one earlier in the file is still reported first.
    assert_errors(
        Code::Syntax,
        &[("debounce\nlater @", 1, 1), ("a @\ndebounce", 1, 3)],
    );
    assert_errors(Code::DuplicateKey, &[("a 1\na 2\nb \"\\q\"", 2, 1)]);
    assert_errors(Code::BadEscape, &[("a \"\\q\"\na 1\na 2", 1, 4)]);
}

#[test]
fn blocks_and_lists_nest_up_to_the_limit() {
    let nested = |depth: usize| format!("a {}{}", "[".repeat(depth), "]".repeat(depth));
    parse_ok(&nested(64));
    assert_errors(Code::Limit, &[(&nested(65), 1, 67)]);
    assert_errors(
        Code::Limit,
        &[(
            &format!("a {}1{}", "{ b ".repeat(65), " }".repeat(65)),
            1,
            259,
        )],
    );
}

// The limit protects programs reading untrusted files: deep input stops
// with an error instead of overflowing the stack.
#[test]
fn deep_input_stops_at_the_limit() {
    let (error, _) = parse_err(&format!("a {}", "[".repeat(1_000_000)));
    assert_eq!(error.code(), Code::Limit);
}

#[test]
fn apps_can_change_the_nesting_limit() {
    let mut sources = Sources::new();
    let file = sources.add("test.kugi", format!("{VERSION_LINE}a [[1]]"));
    let limits = Limits {
        nesting: 1,
        ..Limits::default()
    };
    assert_eq!(
        parse(&sources, file, &limits, &Repeatable::default())
            .unwrap_err()
            .code(),
        Code::Limit
    );
}
