use alloc::string::String;

use crate::load::path::{NeedsHome, folder_of, is_inside, matches, resolve, wildcard};

#[test]
fn include_paths_resolve_from_the_including_folder() {
    let home = Some("/home/dustin");
    assert_eq!(resolve("conf.d/a.kugi", "/etc/stasis", home), Ok(String::from("/etc/stasis/conf.d/a.kugi")));
    assert_eq!(resolve("/usr/share/x.kugi", "/etc/stasis", home), Ok(String::from("/usr/share/x.kugi")));
    assert_eq!(resolve("~/.config/x.kugi", "/etc", home), Ok(String::from("/home/dustin/.config/x.kugi")));
    assert_eq!(resolve("~/x.kugi", "/etc", None), Err(NeedsHome));
    assert_eq!(folder_of("/etc/stasis/stasis.kugi"), "/etc/stasis");
    assert_eq!(folder_of("/stasis.kugi"), "/");
    assert_eq!(folder_of("stasis.kugi"), ".");
}

// Wildcards work only in the last part of a path.
#[test]
fn wildcards_live_in_the_last_part() {
    assert_eq!(wildcard("/etc/stasis/conf.d/*.kugi"), Some(("/etc/stasis/conf.d", "*.kugi")));
    assert_eq!(wildcard("/etc/*/stasis.kugi"), None);
    assert_eq!(wildcard("/etc/stasis.kugi"), None);
}

#[test]
fn wildcards_match_names_but_never_hidden_files() {
    for (pattern, name) in [("*.kugi", "10-lock.kugi"), ("??-*.kugi", "10-lock.kugi"), ("*", "x"), ("a*b*c", "aXbYbZc")] {
        assert!(matches(pattern, name), "{pattern} {name}");
    }
    for (pattern, name) in [("*.kugi", "lock.conf"), ("?.kugi", "10.kugi"), ("*.kugi", ".hidden.kugi"), ("*", ".x")] {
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
