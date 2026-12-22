//! The kugi command.

use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::{env, fs};

use kugi::{Data, Loaded, PathErrorKind, Style, Value, load_file};

const USAGE: &str = "\
Usage: kugi <command> <file> [path]

Commands:
  check <file>         Checks a file and its includes
  fmt [--check] <file> Rewrites a file in the standard layout, or with
                       --check, says whether it is in it
  eval <file>          Prints the merged result as JSON
  get <file> <path>    Prints one value, like profile.gaming.debounce

Exit codes are 0 for success, 1 for an invalid config and 2 for a usage
or file error.";

/// Exit codes from the spec.
const INVALID: u8 = 1;
const USAGE_ERROR: u8 = 2;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["check", file] => check(file),
        ["eval", file] => eval(file),
        ["get", file, path] => get(file, path),
        ["fmt", file] => fmt(file, false),
        ["fmt", "--check", file] => fmt(file, true),
        ["-h" | "--help" | "help"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        ["-V" | "--version"] => {
            println!("kugi {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [] => usage("a command is needed"),
        [command @ ("check" | "eval" | "get" | "fmt"), ..] => {
            usage(&format!("{command} takes different arguments"))
        }
        [command, ..] => usage(&format!("unknown command {command}")),
    }
}

fn check(file: &str) -> ExitCode {
    run(file, |loaded| {
        for warning in &loaded.warnings {
            eprintln!("{}", warning.report(&loaded.sources, style()));
        }
        let included = loaded.files.len() - 1;
        match included {
            0 => println!("{file} is valid"),
            1 => println!("{file} is valid, with 1 included file"),
            _ => println!("{file} is valid, with {included} included files"),
        }
        ExitCode::SUCCESS
    })
}

fn eval(file: &str) -> ExitCode {
    run(file, |loaded| {
        print!("{}", loaded.config.to_json());
        ExitCode::SUCCESS
    })
}

fn get(file: &str, path: &str) -> ExitCode {
    run(file, |loaded| match loaded.config.get(path) {
        // Text prints as it is, so scripts can use it directly.
        Ok(item) => {
            match &item.data {
                Data::Value(Value::String(text) | Value::Choice(text)) => println!("{text}"),
                _ => print!("{}", item.to_json()),
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("kugi: {error}");
            match error.kind {
                PathErrorKind::Malformed => ExitCode::from(USAGE_ERROR),
                PathErrorKind::Missing => ExitCode::from(INVALID),
            }
        }
    })
}

/// Formats one file, leaving its includes alone. With `check`, nothing is
/// written, and a file that isn't formatted is a failure.
fn fmt(file: &str, check: bool) -> ExitCode {
    let bytes = match readable(file).and_then(|()| fs::read(file)) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("kugi: can't read {file}: {}", reason(&error));
            return ExitCode::from(USAGE_ERROR);
        }
    };
    let formatted = match kugi::format(file, &bytes) {
        Ok(formatted) => formatted,
        Err(failed) => {
            eprintln!("{}", failed.report(style()));
            return ExitCode::from(INVALID);
        }
    };
    let unchanged = formatted.as_bytes() == bytes.as_slice();
    match (check, unchanged) {
        (_, true) => println!("{file} is formatted"),
        (true, false) => {
            println!("{file} is not formatted");
            return ExitCode::from(INVALID);
        }
        (false, false) => {
            if let Err(error) = fs::write(file, formatted) {
                eprintln!("kugi: can't write {file}: {}", reason(&error));
                return ExitCode::from(USAGE_ERROR);
            }
            println!("formatted {file}");
        }
    }
    ExitCode::SUCCESS
}

/// Whether `file` is a file kugi can read.
fn readable(file: &str) -> io::Result<()> {
    fs::metadata(file).and_then(|metadata| match metadata.is_dir() {
        true => Err(io::Error::from(io::ErrorKind::IsADirectory)),
        false => fs::File::open(file).map(drop),
    })
}

/// Loads `file` and hands the result to `done`, or draws the error on
/// stderr.
fn run(file: &str, done: impl FnOnce(&Loaded) -> ExitCode) -> ExitCode {
    if let Err(error) = readable(file) {
        eprintln!("kugi: can't read {file}: {}", reason(&error));
        return ExitCode::from(USAGE_ERROR);
    }
    match load_file(file) {
        Ok(loaded) => done(&loaded),
        Err(failed) => {
            eprintln!("{}", failed.report(style()));
            ExitCode::from(INVALID)
        }
    }
}

/// Color only on a terminal, and never when NO_COLOR is set.
fn style() -> Style {
    let no_color = env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    if io::stderr().is_terminal() && !no_color {
        Style::Ansi
    } else {
        Style::Plain
    }
}

fn reason(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => String::from("it doesn't exist"),
        io::ErrorKind::PermissionDenied => String::from("permission denied"),
        io::ErrorKind::IsADirectory => String::from("it is a folder"),
        _ => error.to_string(),
    }
}

fn usage(problem: &str) -> ExitCode {
    eprintln!("kugi: {problem}\n\n{USAGE}");
    ExitCode::from(USAGE_ERROR)
}
