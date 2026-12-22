//! The kugi command.

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use std::{env, fs};

use kugi::{Data, Error, Loaded, Options, Path, Sources, StdFiles, Style, Value, load};

const USAGE: &str = "\
Usage: kugi <command> <file> [path]

Commands:
  check <file>         Checks a file and its includes
  eval <file>          Prints the merged result as JSON
  get <file> <path>    Prints one value, like lock-screen.timeout or
                       'profile.\"gaming\".debounce'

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
        ["-h" | "--help" | "help"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        ["-V" | "--version"] => {
            println!("kugi {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [] => usage("a command is needed"),
        [command @ ("check" | "eval" | "get"), ..] => usage(&format!("{command} takes different arguments")),
        [command, ..] => usage(&format!("unknown command {command}")),
    }
}

fn check(file: &str) -> ExitCode {
    run(file, |loaded, sources| {
        for warning in &loaded.warnings {
            show(warning, sources);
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
    run(file, |loaded, _| {
        print!("{}", loaded.config.to_json());
        ExitCode::SUCCESS
    })
}

fn get(file: &str, path: &str) -> ExitCode {
    let path = match Path::parse(path) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("kugi: {error}");
            return ExitCode::from(USAGE_ERROR);
        }
    };
    run(file, |loaded, _| match loaded.config.get(&path) {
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
            ExitCode::from(INVALID)
        }
    })
}

/// Loads `file` and hands the result to `done`, or draws the error on
/// stderr.
fn run(file: &str, done: impl FnOnce(&Loaded, &Sources) -> ExitCode) -> ExitCode {
    let readable = fs::metadata(file).and_then(|metadata| match metadata.is_dir() {
        true => Err(io::Error::from(io::ErrorKind::IsADirectory)),
        false => fs::File::open(file).map(drop),
    });
    if let Err(error) = readable {
        eprintln!("kugi: can't read {file}: {}", reason(&error));
        return ExitCode::from(USAGE_ERROR);
    }
    let options = Options {
        home: env::var("HOME").ok().filter(|home| !home.is_empty()),
        ..Options::default()
    };
    let mut sources = Sources::new();
    match load(&mut sources, &StdFiles, file, &options) {
        Ok(loaded) => done(&loaded, &sources),
        Err(error) => {
            show(&error, &sources);
            ExitCode::from(INVALID)
        }
    }
}

fn show(error: &Error, sources: &Sources) {
    let _ = writeln!(io::stderr(), "{}", error.report(sources, style()));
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
