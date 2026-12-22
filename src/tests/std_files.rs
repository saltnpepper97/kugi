use alloc::string::String;
use alloc::vec::Vec;
use std::os::unix::fs::symlink;
use std::{fs, process};

use crate::{FileError, Files, StdFiles};

// The contract the loader relies on: links resolve to one real path,
// listings hold files only, and a missing file is NotFound.
#[test]
fn std_files_keep_the_files_contract() {
    let root = std::env::temp_dir().join(alloc::format!("kugi-std-files-{}", process::id()));
    let path = |name: &str| String::from(root.join(name).to_str().unwrap());
    fs::create_dir_all(root.join("folder")).unwrap();
    fs::write(root.join("a.kugi"), ":: version 1").unwrap();
    symlink(root.join("a.kugi"), root.join("link.kugi")).unwrap();

    let files = StdFiles;
    let real = files.real_path(&path("a.kugi")).unwrap();
    assert_eq!(files.real_path(&path("link.kugi")).unwrap(), real);
    assert_eq!(files.read(&path("link.kugi")).unwrap(), b":: version 1");
    let mut names: Vec<String> = files.list(root.to_str().unwrap()).unwrap();
    names.sort();
    assert_eq!(names, ["a.kugi", "link.kugi"]);
    assert_eq!(files.read(&path("gone.kugi")), Err(FileError::NotFound));
    assert_eq!(
        files.real_path(&path("gone.kugi")),
        Err(FileError::NotFound)
    );
    assert_eq!(files.list(&path("gone")), Err(FileError::NotFound));

    fs::remove_dir_all(&root).unwrap();
}
