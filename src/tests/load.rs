use alloc::format;
use alloc::string::String;
use alloc::vec;

use super::MemoryFiles;
use crate::load::path::{NeedsHome, folder_of, is_inside, matches, resolve, wildcard};
use crate::{Limits, Loaded, Options, load};

#[test]
fn include_paths_resolve_from_the_including_folder() {
    let home = Some("/home/dustin");
    assert_eq!(
        resolve("conf.d/a.kugi", "/etc/stasis", home),
        Ok(String::from("/etc/stasis/conf.d/a.kugi"))
    );
    assert_eq!(
        resolve("/usr/share/x.kugi", "/etc/stasis", home),
        Ok(String::from("/usr/share/x.kugi"))
    );
    assert_eq!(
        resolve("~/.config/x.kugi", "/etc", home),
        Ok(String::from("/home/dustin/.config/x.kugi"))
    );
    assert_eq!(resolve("~/x.kugi", "/etc", None), Err(NeedsHome));
    assert_eq!(folder_of("/etc/stasis/stasis.kugi"), "/etc/stasis");
    assert_eq!(folder_of("/stasis.kugi"), "/");
    assert_eq!(folder_of("stasis.kugi"), ".");
}

// Wildcards work only in the last part of a path.
#[test]
fn wildcards_live_in_the_last_part() {
    assert_eq!(
        wildcard("/etc/stasis/conf.d/*.kugi"),
        Some(("/etc/stasis/conf.d", "*.kugi"))
    );
    assert_eq!(wildcard("/etc/*/stasis.kugi"), None);
    assert_eq!(wildcard("/etc/stasis.kugi"), None);
}

#[test]
fn wildcards_match_names_but_never_hidden_files() {
    for (pattern, name) in [
        ("*.kugi", "10-lock.kugi"),
        ("??-*.kugi", "10-lock.kugi"),
        ("*", "x"),
        ("a*b*c", "aXbYbZc"),
    ] {
        assert!(matches(pattern, name), "{pattern} {name}");
    }
    for (pattern, name) in [
        ("*.kugi", "lock.conf"),
        ("?.kugi", "10.kugi"),
        ("*.kugi", ".hidden.kugi"),
        ("*", ".x"),
    ] {
        assert!(!matches(pattern, name), "{pattern} {name}");
    }
}

// A folder named like an allowed folder must not count as inside it.
#[test]
fn inside_means_inside_the_folder() {
    assert!(is_inside("/etc/stasis/a.kugi", "/etc/stasis"));
    assert!(is_inside("/etc/stasis/a.kugi", "/etc/stasis/"));
    assert!(is_inside("/etc/stasis", "/etc/stasis"));
    assert!(!is_inside("/etc/stasis-evil/a.kugi", "/etc/stasis"));
    assert!(is_inside("/anything", "/"));
}

fn loaded(files: &MemoryFiles, options: &Options) -> Loaded {
    match load(files, "/etc/app/main.kugi", options) {
        Ok(loaded) => loaded,
        Err(failed) => panic!("{failed}"),
    }
}

/// The error as `code file:line`, the way the suite's expected.error
/// files write it.
fn failure(files: &MemoryFiles, options: &Options) -> String {
    let failed = load(files, "/etc/app/main.kugi", options).expect_err("the load should fail");
    let (error, sources) = (&failed.error, &failed.sources);
    let line = sources.position(error.primary().span).line;
    format!(
        "{} {}:{line}",
        error.code(),
        sources.name(error.primary().span.file)
    )
}

fn main_file(text: &str) -> MemoryFiles {
    MemoryFiles::default().with("/etc/app/main.kugi", &format!(":: version 1\n{text}"))
}

fn debounce(loaded: &Loaded) -> String {
    format!("{:?}", loaded.config.settings.get("debounce").unwrap().data)
}

// An include takes effect where it is written, so defaults go at the top
// and drop-ins at the bottom.
#[test]
fn includes_take_effect_where_they_are_written() {
    let files =
        main_file(":: include \"defaults.kugi\"\ndebounce 5s\n:: include \"conf.d/*.kugi\"")
            .with("/etc/app/defaults.kugi", ":: version 1\ndebounce 1s")
            .with("/etc/app/conf.d/20-b.kugi", ":: version 1\ndebounce 9s")
            .with("/etc/app/conf.d/10-a.kugi", ":: version 1\ndebounce 7s");
    let loaded = loaded(&files, &Options::default());
    assert_eq!(debounce(&loaded), "Value(Duration(9000))");
    assert_eq!(
        loaded.files,
        [
            "/etc/app/main.kugi",
            "/etc/app/defaults.kugi",
            "/etc/app/conf.d/10-a.kugi",
            "/etc/app/conf.d/20-b.kugi"
        ],
    );
    assert_eq!(loaded.folders, ["/etc/app/conf.d"]);
}

// Hidden files are skipped, and no match is fine, even when the folder
// doesn't exist yet: it is still reported, so an app can watch for it.
#[test]
fn wildcards_skip_hidden_files_and_may_match_nothing() {
    let files =
        main_file("debounce 1s\n:: include \"conf.d/*.kugi\"\n:: include \"none.d/*.kugi\"")
            .with("/etc/app/conf.d/.hidden.kugi", ":: version 1\ndebounce 9s")
            .with("/etc/app/conf.d/notes.txt", "not kugi");
    let loaded = loaded(&files, &Options::default());
    assert_eq!(debounce(&loaded), "Value(Duration(1000))");
    assert_eq!(loaded.folders, ["/etc/app/conf.d", "/etc/app/none.d"]);
}

#[test]
fn a_missing_include_is_an_error_unless_it_is_optional() {
    let files = main_file(":: include? \"local.kugi\"\n:: include \"gone.kugi\"");
    assert_eq!(
        failure(&files, &Options::default()),
        "include-missing /etc/app/main.kugi:3"
    );
    let error = load(
        &MemoryFiles::default(),
        "/etc/app/main.kugi",
        &Options::default(),
    )
    .unwrap_err()
    .error;
    assert_eq!(
        format!("{} {}", error.code(), error.message()),
        "include-missing /etc/app/main.kugi doesn't exist"
    );
}

#[test]
fn home_includes_need_a_home_folder() {
    let files = main_file(":: include \"~/.config/app.kugi\"")
        .with("/home/d/.config/app.kugi", ":: version 1\ndebounce 3s");
    assert_eq!(
        failure(&files, &Options::default()),
        "include-missing /etc/app/main.kugi:2"
    );
    let options = Options {
        home: Some(String::from("/home/d")),
        ..Options::default()
    };
    assert_eq!(debounce(&loaded(&files, &options)), "Value(Duration(3000))");
}

#[test]
fn a_file_that_includes_itself_is_a_cycle() {
    let files = main_file(":: include \"a.kugi\"")
        .with("/etc/app/a.kugi", ":: version 1\n:: include \"b.kugi\"")
        .with("/etc/app/b.kugi", ":: version 1\n:: include \"main.kugi\"");
    assert_eq!(
        failure(&files, &Options::default()),
        "include-cycle /etc/app/b.kugi:2"
    );
    assert_eq!(
        failure(&main_file(":: include \"main.kugi\""), &Options::default()),
        "include-cycle /etc/app/main.kugi:2"
    );
}

// Files compare by real path, so a link is the same file as its target.
#[test]
fn a_file_loaded_twice_is_an_error() {
    let files = main_file(":: include \"a.kugi\"\n:: include \"a.kugi\"")
        .with("/etc/app/a.kugi", ":: version 1");
    assert_eq!(
        failure(&files, &Options::default()),
        "include-twice /etc/app/main.kugi:3"
    );
    let files = main_file(":: include \"a.kugi\"\n:: include \"/usr/share/app/a.kugi\"")
        .with("/usr/share/app/a.kugi", ":: version 1")
        .link("/etc/app/a.kugi", "/usr/share/app/a.kugi");
    assert_eq!(
        failure(&files, &Options::default()),
        "include-twice /etc/app/main.kugi:3"
    );
}

// The check uses real paths, so a link can't escape the allowed folders,
// and a folder named like an allowed one is not inside it.
#[test]
fn includes_stay_in_the_allowed_folders() {
    let options = Options {
        allowed: Some(vec![
            String::from("/etc/app"),
            String::from("/usr/share/app"),
        ]),
        ..Options::default()
    };
    let files = main_file(":: include \"/usr/share/app/defaults.kugi\"")
        .with("/usr/share/app/defaults.kugi", ":: version 1");
    loaded(&files, &options);
    for files in [
        main_file(":: include \"/etc/passwd.kugi\"").with("/etc/passwd.kugi", ":: version 1"),
        main_file(":: include \"/etc/app-evil/x.kugi\"")
            .with("/etc/app-evil/x.kugi", ":: version 1"),
        main_file(":: include \"x.kugi\"")
            .with("/root/x.kugi", ":: version 1")
            .link("/etc/app/x.kugi", "/root/x.kugi"),
        main_file(":: include \"/root/*.kugi\"").with("/root/x.kugi", ":: version 1"),
    ] {
        assert_eq!(
            failure(&files, &options),
            "include-denied /etc/app/main.kugi:2"
        );
    }
}

#[test]
fn loads_stop_at_the_limits() {
    let chain = |levels: usize| {
        let mut files = main_file(":: include \"1.kugi\"");
        for level in 1..=levels {
            files = files.with(
                &format!("/etc/app/{level}.kugi"),
                &format!(":: version 1\n:: include? \"{}.kugi\"", level + 1),
            );
        }
        files
    };
    loaded(&chain(16), &Options::default());
    assert_eq!(
        failure(&chain(17), &Options::default()),
        "limit /etc/app/16.kugi:2"
    );

    let files = main_file(":: include \"conf.d/*.kugi\"")
        .with("/etc/app/conf.d/a.kugi", ":: version 1")
        .with("/etc/app/conf.d/b.kugi", ":: version 1");
    let options = Options {
        limits: Limits {
            files: 2,
            ..Limits::default()
        },
        ..Options::default()
    };
    assert_eq!(failure(&files, &options), "limit /etc/app/main.kugi:2");

    let files = main_file(":: include \"big.kugi\"").with(
        "/etc/app/big.kugi",
        &format!(":: version 1\n// {}", "x".repeat(100)),
    );
    let options = Options {
        limits: Limits {
            file_size: 100,
            ..Limits::default()
        },
        ..Options::default()
    };
    assert_eq!(failure(&files, &options), "limit /etc/app/main.kugi:2");
}

// Switched-off includes are skipped, and warnings from every file reach
// the app.
#[test]
fn switched_off_includes_are_skipped_and_warnings_are_kept() {
    let files = main_file("-- :: include \"gone.kugi\"\n:: include \"a.kugi\"")
        .with("/etc/app/a.kugi", ":: version 1\n-- a 1\n-- a 2");
    let loaded = loaded(&files, &Options::default());
    assert_eq!(loaded.warnings.len(), 1);
}
