//! Runs the shared test suite in `suite/`.
//!
//! Each case is a folder holding `input.kugi` and one answer:
//! `expected.json`, the merged result, or `expected.error`, one line
//! naming the code, file and line, like `duplicate-key input.kugi:31`.
//! Optional `repeat` and `replace` files list the case's repeatable keys
//! and the keys it replaces whole, one path per line. Includes may read
//! only from the case's own folder, and file names in errors are
//! relative to it. JSON is compared by meaning, so spacing,
//! key order and `1` against `1.0` don't matter.
//!
//! Every case also checks the formatter: formatting must not change what
//! a file means, and formatting twice must give the same file as once.

use std::fs;
use std::path::{Path, PathBuf};

use kugi::{FileError, Files, Options, Repeatable, StdFiles, format, load};
use serde_json::Value as Json;

#[test]
fn suite() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("suite");
    let mut cases: Vec<PathBuf> = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    cases.sort();
    assert!(!cases.is_empty(), "the suite has no cases");

    let failures: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let name = case.file_name().unwrap().to_string_lossy();
            run(case).err().map(|problem| format!("{name}: {problem}"))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} cases failed:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n"),
    );
}

fn run(case: &Path) -> Result<(), String> {
    check(case, &StdFiles, true)
        .and_then(|()| check(case, &Formatted, false))
        .and_then(|()| formats_once(case))
}

/// Files from the file system, each formatted as it is read. A file that
/// can't be formatted is read as it is.
struct Formatted;

impl Files for Formatted {
    fn read(&self, path: &str) -> Result<Vec<u8>, FileError> {
        let bytes = StdFiles.read(path)?;
        Ok(format(path, &bytes).map_or(bytes, String::into_bytes))
    }

    fn real_path(&self, path: &str) -> Result<String, FileError> {
        StdFiles.real_path(path)
    }

    fn list(&self, folder: &str) -> Result<Vec<String>, FileError> {
        StdFiles.list(folder)
    }
}

/// Formatting each Kugi file in the case twice gives what formatting once
/// does.
fn formats_once(case: &Path) -> Result<(), String> {
    let mut folders = vec![case.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "kugi")
            {
                let name = path.to_str().unwrap();
                if let Ok(once) = format(name, &fs::read(&path).unwrap())
                    && format(name, once.as_bytes()).ok().as_ref() != Some(&once)
                {
                    return Err(format!("formatting {} twice changes it", path.display()));
                }
            }
        }
    }
    Ok(())
}

/// Loads the case and compares the result with its answer. Formatting
/// may move lines, so `lines` says whether error lines must match too.
fn check(case: &Path, files: &dyn Files, lines: bool) -> Result<(), String> {
    let folder = fs::canonicalize(case).unwrap().to_str().unwrap().to_owned();
    let paths = |name: &str| -> Vec<String> {
        let text = fs::read_to_string(case.join(name)).unwrap_or_default();
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(String::from)
            .collect()
    };
    let options = Options {
        allowed: Some(vec![folder.clone()]),
        repeatable: Repeatable::new(paths("repeat")),
        replaced: paths("replace"),
        ..Options::default()
    };
    let result = load(files, &format!("{folder}/input.kugi"), &options);
    let expected_json = fs::read_to_string(case.join("expected.json")).ok();
    let expected_error = fs::read_to_string(case.join("expected.error")).ok();

    match (result, expected_json, expected_error) {
        (Ok(loaded), Some(expected), None) => {
            let expected: Json = serde_json::from_str(&expected)
                .map_err(|error| format!("expected.json: {error}"))?;
            let actual: Json = serde_json::from_str(&loaded.config.to_json()).unwrap();
            if same(&actual, &expected) {
                Ok(())
            } else if lines {
                Err(format!("got {actual}"))
            } else {
                Err(format!("formatting changed the meaning, to {actual}"))
            }
        }
        (Err(failed), None, Some(expected)) => {
            let (error, sources) = (&failed.error, &failed.sources);
            let file = sources.name(error.primary().span.file);
            let file = file.strip_prefix(&format!("{folder}/")).unwrap_or(file);
            let line = sources.position(error.primary().span).line;
            let actual = format!("{} {file}:{line}", error.code());
            let matches = match lines {
                true => actual == expected.trim(),
                false => expected.split_whitespace().next() == Some(error.code().name()),
            };
            if matches {
                Ok(())
            } else {
                let formatted = if lines { "" } else { "formatted, " };
                Err(format!(
                    "{formatted}got {actual}, from {}",
                    error.line(sources)
                ))
            }
        }
        (Ok(_), None, Some(expected)) => Err(format!("loaded, but expected {}", expected.trim())),
        (Err(failed), Some(_), None) => Err(format!(
            "expected a config, got {}",
            failed.error.line(&failed.sources)
        )),
        _ => Err(String::from(
            "needs exactly one of expected.json and expected.error",
        )),
    }
}

/// Whether two JSON values mean the same. Numbers compare as integers when
/// both are, so large ones stay exact, and otherwise as floats, bit for
/// bit, so -0.0 differs from 0.
fn same(actual: &Json, expected: &Json) -> bool {
    match (actual, expected) {
        (Json::Number(a), Json::Number(b)) => match (a.as_i64(), b.as_i64()) {
            (Some(a), Some(b)) if !actual.is_f64() && !expected.is_f64() => a == b,
            _ => a.as_f64().map(f64::to_bits) == b.as_f64().map(f64::to_bits),
        },
        (Json::Array(a), Json::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Json::Object(a), Json::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| same(value, other)))
        }
        _ => actual == expected,
    }
}
