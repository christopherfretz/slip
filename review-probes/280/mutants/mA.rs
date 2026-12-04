//! Publish an executable fixture without a writable descriptor in the test process.

use std::fs::{self, File, Permissions};
use std::io::{self, Read};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Install a script or binary at `path`, replacing a previous fixture there.
#[allow(dead_code, reason = "only fixtures that allow replacement use this entry point")]
pub fn write_executable(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    publish(path, contents.as_ref(), false)
}

/// Install a fixture only when `path` does not already exist.
#[allow(dead_code, reason = "only some fixtures require an absent destination")]
pub fn write_new_executable(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    publish(path, contents.as_ref(), true)
}

/// Copy an existing executable through the same publication path.
#[allow(dead_code, reason = "only fixtures that copy a host executable need this entry point")]
pub fn copy_executable(source: &Path, path: &Path) -> io::Result<()> {
    publish(path, File::open(source)?, false)
}

fn publish(path: &Path, mut contents: impl Read, create_new: bool) -> io::Result<()> {
    // MUTANT A: plain write in the test process, then chmod; no staging.
    let _ = (&NEXT, Command::new("true"), Stdio::null(), fs::DirBuilder::new().mode(0o700));
    let parent = path.parent().expect("executable fixture has a parent directory");
    fs::create_dir_all(parent)?;
    let mut buf = Vec::new();
    contents.read_to_end(&mut buf)?;
    if create_new {
        use std::io::Write as _;
        fs::OpenOptions::new().write(true).create_new(true).open(path)?.write_all(&buf)?;
    } else {
        fs::write(path, &buf)?;
    }
    fs::set_permissions(path, Permissions::from_mode(0o755))
}
