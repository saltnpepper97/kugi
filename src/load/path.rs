//! Include paths. Kugi paths are Unix paths for now: `/` separates folders,
//! and `~/` starts at the home folder the app passes in.

use alloc::format;
use alloc::string::String;

/// An include path that starts with `~/` when the app passed no home
/// folder.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NeedsHome;

/// The path an include names, relative to the folder of the file that
/// holds the include.
pub(crate) fn resolve(path: &str, folder: &str, home: Option<&str>) -> Result<String, NeedsHome> {
    if let Some(rest) = path.strip_prefix("~/") {
        return home.map(|home| join(home, rest)).ok_or(NeedsHome);
    }
    if path.starts_with('/') {
        return Ok(String::from(path));
    }
    Ok(join(folder, path))
}

fn join(folder: &str, path: &str) -> String {
    format!("{}/{path}", folder.trim_end_matches('/'))
}

/// The folder a file's path is in.
pub(crate) fn folder_of(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some(("", _)) => "/",
        Some((folder, _)) => folder,
        None => ".",
    }
}

/// The folder and pattern of a path whose last part has `*` or `?`.
/// Wildcards only work in the last part.
pub(crate) fn wildcard(path: &str) -> Option<(&str, &str)> {
    let (folder, last) = match path.rsplit_once('/') {
        Some(("", last)) => ("/", last),
        Some(split) => split,
        None => (".", path),
    };
    last.contains(['*', '?']).then_some((folder, last))
}

/// Whether a file name matches a wildcard pattern. `*` matches any run of
/// characters and `?` any one. Hidden files never match.
pub(crate) fn matches(pattern: &str, name: &str) -> bool {
    if name.starts_with('.') {
        return false;
    }
    let pattern: alloc::vec::Vec<char> = pattern.chars().collect();
    let name: alloc::vec::Vec<char> = name.chars().collect();
    let (mut p, mut n) = (0, 0);
    // The last `*` seen, and where in the name it started matching.
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&c) if c == '?' || c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => match star {
                // Let the last `*` take one more character and retry.
                Some((star_p, star_n)) => {
                    star = Some((star_p, star_n + 1));
                    p = star_p + 1;
                    n = star_n + 1;
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// Whether `path` is `folder` or inside it.
pub(crate) fn is_inside(path: &str, folder: &str) -> bool {
    let folder = folder.trim_end_matches('/');
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}
