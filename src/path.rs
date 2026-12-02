use std::env;
use std::ffi::OsStr;
use std::fs::File;
use std::path::{Path, PathBuf};

pub trait PathToStringExt {
    fn to_string(&self) -> String;
}

impl PathToStringExt for PathBuf {
    fn to_string(&self) -> String {
        self.to_string_lossy().into_owned()
    }
}

impl PathToStringExt for OsStr {
    fn to_string(&self) -> String {
        self.to_string_lossy().into_owned()
    }
}

impl PathToStringExt for Path {
    fn to_string(&self) -> String {
        self.to_string_lossy().into_owned()
    }
}

pub fn get_extension<P: AsRef<Path>>(chk_path: P) -> Option<String> {
    chk_path.as_ref().extension().map(|e| e.to_string())
}

// Checks if file exists.
pub fn file_exists<P: AsRef<Path>>(chk_path: P) -> bool {
    chk_path.as_ref().exists()
}

pub fn file_readable<P: AsRef<Path>>(chk_path: P) -> bool {
    File::open(chk_path).is_ok()
}

pub fn basename<P: AsRef<Path>>(chk_path: P) -> String {
    chk_path
        .as_ref()
        .file_name()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_string()
}

pub fn file_writable<P: AsRef<Path>>(chk_path: P) -> bool {
    !chk_path
        .as_ref()
        .metadata()
        .unwrap()
        .permissions()
        .readonly()
}

pub fn get_parent<P: AsRef<Path>>(chk_path: P) -> String {
    chk_path
        .as_ref()
        .parent()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string()
}

pub fn parent_exists<P: AsRef<Path>>(chk_path: P) -> bool {
    let parent = get_parent(chk_path);
    if !parent.is_empty() {
        file_exists(parent.as_str())
    } else {
        true // Cannot assume true on $CWD (or that it is $CWD)...
    }
}

pub fn parent_writable<P: AsRef<Path>>(chk_path: P) -> bool {
    let parent = get_parent(chk_path);
    if !parent.is_empty() {
        file_writable(parent.as_str())
    } else {
        true // Cannot assume true on $CWD (or that is is $CWD)...
    }
}

pub fn parent_exists_and_writable<P: AsRef<Path>>(chk_path: P) -> bool {
    let path = chk_path.as_ref();
    parent_exists(path) && parent_writable(path)
}

pub fn cwd() -> String {
    match env::current_dir().unwrap().as_os_str().to_str() {
        Some(d) => String::from(d),
        None => String::from("./"),
    }
}
