//! Tests that run the kugi command the way scripts and people do.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// A folder of config files for one test, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Folder {
        let root = std::env::temp_dir().join(format!("kugi-cli-{name}-{}", std::process::id()));
        for (path, text) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Folder(root)
    }

    /// Runs kugi here, giving the exit code, stdout and stderr.
    fn kugi(&self, args: &[&str]) -> (i32, String, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_kugi"))
            .args(args)
            .current_dir(&self.0)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
        (
            output.status.code().unwrap(),
            text(output.stdout),
            text(output.stderr),
        )
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stasis(name: &str) -> Folder {
    Folder::new(
        name,
        &[
            (
                "stasis.kugi",
                ":: version 1\n:: include \"defaults.kugi\"\ndebounce 5s\nprofile \"gaming\" { debounce 1s }\n! a 1\n! a 2\n",
            ),
            (
                "defaults.kugi",
                ":: version 1\nlock { command \"swaylock -f\", timeout 10m }\n",
            ),
            ("bad.kugi", ":: version 1\ndebounce 5M\n"),
        ],
    )
}

// The spec's exit codes: 0 for success, 1 for an invalid config and 2 for
// a usage or file error.
#[test]
fn exit_codes_say_what_went_wrong() {
    let folder = stasis("exit");
    assert_eq!(folder.kugi(&["check", "stasis.kugi"]).0, 0);
    assert_eq!(folder.kugi(&["check", "bad.kugi"]).0, 1);
    assert_eq!(folder.kugi(&["get", "stasis.kugi", "nope"]).0, 1);
    assert_eq!(folder.kugi(&["get", "stasis.kugi", "Bad"]).0, 1);
    for args in [
        &["check", "gone.kugi"][..],
        &["check", "."],
        &["get", "stasis.kugi", "lock..timeout"],
        &["frob"],
        &[],
    ] {
        assert_eq!(folder.kugi(args).0, 2, "{args:?}");
    }
}

// check draws errors and warnings on stderr; only check shows warnings.
#[test]
fn check_reports_problems_on_stderr() {
    let folder = stasis("check");
    let (_, stdout, stderr) = folder.kugi(&["check", "stasis.kugi"]);
    assert_eq!(stdout, "stasis.kugi is valid, with 1 included file\n");
    assert!(
        stderr.starts_with("warning[duplicate-key]: a is defined twice\n"),
        "{stderr}"
    );
    let (_, stdout, stderr) = folder.kugi(&["check", "bad.kugi"]);
    assert_eq!(stdout, "");
    assert!(
        stderr.starts_with("error[bad-unit]: unknown duration unit M\n --> bad.kugi:2:11\n"),
        "{stderr}"
    );
    assert_eq!(folder.kugi(&["eval", "stasis.kugi"]).2, "");
}

#[test]
fn eval_prints_the_merged_json() {
    let (code, stdout, _) = stasis("eval").kugi(&["eval", "stasis.kugi"]);
    assert_eq!(code, 0);
    assert_eq!(
        stdout,
        "{\n  \"lock\": {\n    \"command\": \"swaylock -f\",\n    \"timeout\": 600000\n  },\n  \"debounce\": 5000,\n  \"profile\": {\n    \"gaming\": {\n      \"debounce\": 1000\n    }\n  }\n}\n",
    );
}

// Text prints as it is, for scripts; anything else prints as JSON.
#[test]
fn get_prints_one_value() {
    let folder = stasis("get");
    assert_eq!(
        folder.kugi(&["get", "stasis.kugi", "lock.command"]).1,
        "swaylock -f\n"
    );
    assert_eq!(
        folder
            .kugi(&["get", "stasis.kugi", "profile.gaming.debounce"])
            .1,
        "1000\n"
    );
    assert_eq!(
        folder.kugi(&["get", "stasis.kugi", "profile"]).1,
        "{\n  \"gaming\": {\n    \"debounce\": 1000\n  }\n}\n"
    );
    assert_eq!(
        folder.kugi(&["get", "stasis.kugi", "profile.work"]).2,
        "kugi: profile.work is not set\n  = hint: the only label under profile is gaming\n"
    );
}

// fmt rewrites only when something changes, and --check never writes.
#[test]
fn fmt_rewrites_files_in_the_standard_layout() {
    let folder = Folder::new(
        "fmt",
        &[
            ("messy.kugi", ":: version 1\ndebounce   5s\n"),
            ("bad.kugi", ":: version 1\ndebounce 5M\n"),
        ],
    );
    let messy = folder.0.join("messy.kugi");
    assert_eq!(
        folder.kugi(&["fmt", "--check", "messy.kugi"]),
        (
            1,
            String::from("messy.kugi is not formatted\n"),
            String::new()
        )
    );
    assert_eq!(
        fs::read_to_string(&messy).unwrap(),
        ":: version 1\ndebounce   5s\n"
    );
    assert_eq!(
        folder.kugi(&["fmt", "messy.kugi"]).1,
        "formatted messy.kugi\n"
    );
    assert_eq!(
        fs::read_to_string(&messy).unwrap(),
        ":: version 1\n\ndebounce 5s\n"
    );
    assert_eq!(
        folder.kugi(&["fmt", "--check", "messy.kugi"]),
        (0, String::from("messy.kugi is formatted\n"), String::new())
    );
    assert_eq!(folder.kugi(&["fmt", "bad.kugi"]).0, 1);
    assert_eq!(
        fs::read_to_string(folder.0.join("bad.kugi")).unwrap(),
        ":: version 1\ndebounce 5M\n"
    );
}

// Without --repeat the command guesses: a repeated plain key warns and
// reads as a list. Named with --repeat, it is repeatable and quiet, and
// any other key written twice is an error again.
#[test]
fn repeated_keys_guess_unless_named() {
    let folder = Folder::new(
        "repeat",
        &[(
            "rook.kugi",
            ":: version 1\nautostart {\n  once \"rook-shell\"\n  once \"stasis\"\n}\n",
        )],
    );
    let (code, out, err) = folder.kugi(&["eval", "rook.kugi"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("\"once\": [\n      \"rook-shell\",\n      \"stasis\"\n    ]"),
        "{out}"
    );
    let (code, _, err) = folder.kugi(&["check", "rook.kugi"]);
    assert_eq!(code, 0);
    assert!(err.contains("warning[duplicate-key]"), "{err}");

    let (code, _, err) = folder.kugi(&["check", "rook.kugi", "--repeat", "autostart.once"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let (code, _, err) = folder.kugi(&["check", "rook.kugi", "--repeat", "autostart.always"]);
    assert_eq!(code, 1);
    assert!(err.contains("error[duplicate-key]"), "{err}");
    let (code, _, _) = folder.kugi(&["check", "rook.kugi", "--repeat"]);
    assert_eq!(code, 2);
}

// --replace makes a later file's entry replace the earlier one whole.
#[test]
fn replace_names_keys_replaced_whole() {
    let folder = Folder::new(
        "replace",
        &[
            (
                "halley.kugi",
                ":: version 1\nbind \"Mod+q\" { spawn \"foot\" }\n:: include \"user.kugi\"\n",
            ),
            ("user.kugi", ":: version 1\nbind \"Mod+q\" close\n"),
        ],
    );
    let (code, _, err) = folder.kugi(&["eval", "halley.kugi"]);
    assert_eq!(code, 1);
    assert!(err.contains("error[shape-change]"), "{err}");
    let (code, out, err) = folder.kugi(&["get", "halley.kugi", "bind.Mod+q", "--replace", "bind"]);
    assert_eq!((code, out.as_str()), (0, "close\n"), "{err}");
}
