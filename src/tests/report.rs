use alloc::string::String;

use super::MemoryFiles;
use crate::{Options, Style, load};

fn report(files: &MemoryFiles, style: Style) -> String {
    load(files, "/etc/app.kugi", &Options::default())
        .unwrap_err()
        .report(style)
}

fn plain(text: &str) -> String {
    report(
        &MemoryFiles::default().with("/etc/app.kugi", text),
        Style::Plain,
    )
}

// Lines between the places are skipped with ..., and line numbers line
// up in a gutter as wide as the longest.
#[test]
fn reports_show_each_place_with_its_line() {
    let mut text = String::from(":: version 1\ndpms {\n  timeout 5m\n}\n");
    for key in ["a", "b", "c", "d", "e", "f", "g", "h"] {
        text.push_str(&alloc::format!("{key} 1\n"));
    }
    text.push_str("dpms {\n  timeout 6m\n}\n");
    assert_eq!(
        plain(&text),
        "error[duplicate-key]: dpms is defined twice
  --> /etc/app.kugi:13:1
   |
 2 | dpms {
   | ---- first defined here
...
13 | dpms {
   | ^^^^ defined again here
   |
   = hint: merge them, or switch one off with --
",
    );
    // Neighboring lines need no ...
    assert_eq!(
        plain(":: version 1\nbind \"q\" close\nbind close"),
        "error[mixed-labels]: bind is both labeled and unlabeled
 --> /etc/app.kugi:3:1
  |
2 | bind \"q\" close
  | ---- first written here
3 | bind close
  | ^^^^
",
    );
}

// Places in another file get their own section, marked :::.
#[test]
fn reports_name_each_file_they_point_into() {
    let files = MemoryFiles::default()
        .with(
            "/etc/app.kugi",
            ":: version 1\n:: include \"defaults.kugi\"\nlock \"swaylock\"",
        )
        .with("/etc/defaults.kugi", ":: version 1\nlock { timeout 5m }");
    assert_eq!(
        report(&files, Style::Plain),
        "error[shape-change]: lock changes from a block to a value
 --> /etc/app.kugi:3:1
  |
3 | lock \"swaylock\"
  | ^^^^ set as a value here
 ::: /etc/defaults.kugi:2:1
  |
2 | lock { timeout 5m }
  | ---- first set as a block here
  |
  = hint: a later file can change a value, but not its shape
",
    );
}

// Tabs are drawn as four spaces and wide characters take two columns, so
// markers stay under what they mark.
#[test]
fn markers_line_up_after_tabs_and_wide_characters() {
    let report = plain(":: version 1\nlock {\n\tname \"日本\" 5M\n}");
    assert!(
        report.contains("3 |     name \"日本\" 5M\n  |                  ^\n"),
        "{report}"
    );
}

// A main file that couldn't be read has no lines to show.
#[test]
fn reports_without_source_show_only_the_place() {
    assert_eq!(
        report(&MemoryFiles::default(), Style::Plain),
        "error[include-missing]: /etc/app.kugi doesn't exist\n --> /etc/app.kugi:1:1\n",
    );
}

// Color only adds escapes around the same text.
#[test]
fn ansi_reports_are_plain_reports_with_color() {
    let files = MemoryFiles::default().with("/etc/app.kugi", ":: version 1\napps [\"mpv\", 5]");
    let colored = report(&files, Style::Ansi);
    assert!(colored.contains("\x1b[1;31merror[mixed-list]\x1b[0m"));
    let mut stripped = String::new();
    let mut rest = colored.as_str();
    while let Some(start) = rest.find('\x1b') {
        stripped.push_str(&rest[..start]);
        rest = &rest[start + rest[start..].find('m').unwrap() + 1..];
    }
    stripped.push_str(rest);
    assert_eq!(stripped, report(&files, Style::Plain));
}

// Apps print a failed load with {}, so it must be the whole report.
#[test]
fn failed_loads_print_as_their_report() {
    let files = MemoryFiles::default().with("/etc/app.kugi", ":: version 1\ndebounce 5M");
    let failed = load(&files, "/etc/app.kugi", &Options::default()).unwrap_err();
    assert_eq!(alloc::format!("{failed}\n"), failed.report(Style::Plain));
}
