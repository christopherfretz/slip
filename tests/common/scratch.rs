//! Per-invocation scratch storage for integration test fixtures.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A scratch directory owned by one fixture invocation.
pub struct Scratch(PathBuf);

impl Scratch {
    /// Creates a unique child of `root`. Drop removes it unless the case is
    /// unwinding from a panic.
    ///
    /// # Errors
    ///
    /// Returns an error if the label is not a single path component or the
    /// directory cannot be created.
    pub fn new(root: &Path, label: &str) -> io::Result<Self> {
        if label.is_empty() || label.contains(std::path::is_separator) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid scratch label"));
        }
        fs::create_dir_all(root)?;
        let pid = std::process::id();
        loop {
            let serial = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = root.join(format!("{label}-{pid}-{serial}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        self.path()
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        self.path()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("kept failing test scratch {}", self.0.display());
            return;
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}
