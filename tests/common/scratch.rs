//! Per-invocation scratch storage for integration test fixtures.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A scratch directory owned by one fixture invocation.
#[derive(Debug)]
pub struct Scratch(PathBuf);

#[allow(dead_code, reason = "each test target uses a subset of the scratch constructors")]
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

    /// Allocates within an existing work-root provider while retaining the case guard.
    ///
    /// # Errors
    ///
    /// Returns a directory allocation error, as in [`Self::new`].
    pub fn from_root(root: impl FnOnce() -> PathBuf, label: &str) -> io::Result<Self> {
        Self::new(&root(), label)
    }

    /// Allocate on the system's temporary filesystem.
    pub fn in_temp(label: &str) -> io::Result<Self> {
        Self::from_root(std::env::temp_dir, label)
    }

    /// Allocate under the caller's configured test root, or its fallback.
    pub fn in_test_root_or(label: &str, fallback: impl FnOnce() -> PathBuf) -> io::Result<Self> {
        let root = std::env::var_os("SLIP_TEST_ROOT")
            .filter(|v| !v.is_empty())
            .map_or_else(fallback, PathBuf::from);
        Self::new(&root, label)
    }

    pub fn in_test_root_or_temp(label: &str) -> io::Result<Self> {
        Self::in_test_root_or(label, std::env::temp_dir)
    }

    pub fn in_test_root_or_target(label: &str) -> io::Result<Self> {
        if let Some(root) = std::env::var_os("SLIP_TEST_ROOT").filter(|v| !v.is_empty()) {
            return Self::new(Path::new(&root), label);
        }
        Self::in_target(label)
    }

    pub fn in_absolute_test_root_or_temp(label: &str, subdir: &str) -> io::Result<Self> {
        let root = std::env::var_os("SLIP_TEST_ROOT")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .map_or_else(std::env::temp_dir, |path| path.join(subdir));
        Self::new(&root, label)
    }

    pub fn in_target(label: &str) -> io::Result<Self> {
        Self::from_cargo_root(PathBuf::from, label)
    }

    pub fn from_cargo_root(
        root: impl FnOnce(&'static str) -> PathBuf,
        label: &str,
    ) -> io::Result<Self> {
        let target = option_env!("CARGO_TARGET_TMPDIR").ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "CARGO_TARGET_TMPDIR is unavailable")
        })?;
        Self::new(&root(target), label)
    }

    /// Retain ownership while expressing the existing directory's real path.
    pub fn canonicalized(mut self) -> io::Result<Self> {
        self.0 = fs::canonicalize(&self.0)?;
        Ok(self)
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

// Find the process directory made by work_root, even when a case supplies
// a nested root. Folding directories with a twin hold their lock there.
fn sweep_root(scratch: &Path) -> Option<&Path> {
    let package = env!("CARGO_PKG_NAME");
    let prefix = format!("{}.{}.", env!("CARGO_CRATE_NAME"), std::process::id());
    scratch.ancestors().skip(1).find(|dir| {
        let Some(parent) = dir.parent() else { return false };
        let Some(name) = dir.file_name().and_then(|name| name.to_str()) else { return false };
        if parent.file_name().is_none_or(|name| name != package)
            || name
                .strip_prefix(&prefix)
                .is_none_or(|token| u64::from_str_radix(token, 16).is_err())
        {
            return false;
        }
        dir.join(".lock").is_file()
            || (parent.parent().and_then(Path::file_name).is_some_and(|name| name == "folding")
                && std::env::var_os("SLIP_TEST_ROOT")
                    .filter(|value| !value.is_empty())
                    .is_some_and(|base| {
                        Path::new(&base).join(package).join(name).join(".lock").is_file()
                    }))
    })
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if std::thread::panicking() {
            if let Some(root) = sweep_root(&self.0)
                && let Err(err) = fs::write(root.join(".kept-failure"), [])
            {
                eprintln!("could not mark {} for retention: {err}", root.display());
            }
            eprintln!("kept failing test scratch {}", self.0.display());
            return;
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}
