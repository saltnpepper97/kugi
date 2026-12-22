use alloc::string::String;

use crate::format;

fn formatted(text: &str) -> String {
    let once = format("test.kugi", text.as_bytes()).unwrap();
    assert_eq!(
        format("test.kugi", once.as_bytes()).unwrap(),
        once,
        "formatting twice changed the file"
    );
    once
}

// The standard layout: indent, spacing, commas and blank lines change;
// values, labels and comments keep their text.
#[test]
fn files_take_the_standard_layout() {
    let messy = ":: version 1\n// idle settings\nmonitor-media   true\ndebounce 5s\n\n\ninhibit-apps [ \"mpv\",\"firefox*\", ]\nlock-screen {\n\n  timeout 5m\n      command \"loginctl lock-session\"   // locks\n  notify {before 10s,message \"Locking\",}\n\n}\n-- suspend {\ntimeout 30m\n}\nprofile \"gaming\"{inhibit-apps [\"steam_app_*\"]}\nbind 'Super+q' close\napps   \"zoom\"\napps \"vlc\"\nduration 1h30m\nmask 0xff\npath 'C:\\Users'\n\n\n";
    assert_eq!(
        formatted(messy),
        ":: version 1

// idle settings
monitor-media true
debounce 5s

inhibit-apps [\"mpv\", \"firefox*\"]
lock-screen {
  timeout 5m
  command \"loginctl lock-session\" // locks
  notify { before 10s, message \"Locking\" }
}
-- suspend {
  timeout 30m
}
profile \"gaming\" { inhibit-apps [\"steam_app_*\"] }
bind 'Super+q' close
apps \"zoom\"
apps \"vlc\"
duration 1h30m
mask 0xff
path 'C:\\Users'
",
    );
}

// A block or list keeps the form it was written in, except that one line
// past WIDTH is split.
#[test]
fn blocks_keep_their_form_unless_too_wide() {
    assert_eq!(
        formatted(":: version 1\na {\n  b 1\n}\nc { d 1 }\n"),
        ":: version 1\n\na {\n  b 1\n}\nc { d 1 }\n"
    );
    let long = alloc::format!(
        ":: version 1\nnotify {{ message \"{}\", urgency low }}\n",
        "x".repeat(80)
    );
    assert_eq!(
        formatted(&long),
        alloc::format!(
            ":: version 1\n\nnotify {{\n  message \"{}\"\n  urgency low\n}}\n",
            "x".repeat(80)
        ),
    );
}

// Moving a multi-line string to a new indent keeps its text, since lines
// count from the closing quotes.
#[test]
fn multiline_strings_move_with_their_block() {
    assert_eq!(
        formatted(":: version 1\nlock {\n        msg \"\"\"\n  one\n    two\n\n  \"\"\"\n}\n"),
        ":: version 1\n\nlock {\n  msg \"\"\"\n  one\n    two\n\n  \"\"\"\n}\n",
    );
}

#[test]
fn comments_stay_where_they_belong() {
    assert_eq!(
        formatted(
            ":: version 1\napps [\n  \"mpv\", // player\n\n\n  // browsers\n  \"firefox\"\n  -- \"vlc\"\n]\n\n// the end\n"
        ),
        ":: version 1\n\napps [\n  \"mpv\" // player\n\n  // browsers\n  \"firefox\"\n  -- \"vlc\"\n]\n\n// the end\n",
    );
    assert_eq!(
        formatted("// first\n::  version 1\n::  include?  \"a.kugi\""),
        "// first\n:: version 1\n\n:: include? \"a.kugi\"\n"
    );
}

#[test]
fn files_that_arent_kugi_are_not_changed() {
    let failed = format("test.kugi", b":: version 1\ndebounce 5M").unwrap_err();
    assert_eq!(failed.error.code(), crate::Code::BadUnit);
}
