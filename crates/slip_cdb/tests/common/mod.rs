//! Shared test support: a temporary directory removed on drop.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// A fresh directory under `std::env::temp_dir()`, removed when dropped.
pub struct TempDir {
    path: case_scratch::Scratch,
}

impl TempDir {
    pub fn new(tag: &str) -> TempDir {
        let path = case_scratch::Scratch::in_temp(&format!("slip_cdb-test-{tag}"))
            .expect("create temporary directory");
        TempDir { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The directory as a `&str` (temporary directories are UTF-8 in tests).
    pub fn dir(&self) -> &str {
        self.path.to_str().expect("temporary directory is UTF-8")
    }

    /// Writes `contents` to `relative`, creating parent directories.
    pub fn write(&self, relative: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent directory");
        }
        std::fs::write(&path, contents).expect("write file");
        path
    }

    /// The absolute path of `relative`, as a `String`.
    pub fn abs(&self, relative: &str) -> String {
        self.path.join(relative).to_str().expect("UTF-8 path").to_owned()
    }
}

pub fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

#[path = "../../../../tests/common/scratch.rs"]
mod case_scratch;
