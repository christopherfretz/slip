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
    // MUTANT B: the child writes the published path directly (no staging/rename).
    let _ = (&NEXT, fs::DirBuilder::new().mode(0o700), create_new);
    let parent = path.parent().expect("executable fixture has a parent directory");
    fs::create_dir_all(parent)?;
    let mut child = Command::new("sh")
        .args(["-c", "exec cat > \"$1\"", "write-executable"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()?;
    let copied = io::copy(&mut contents, &mut child.stdin.take().expect("piped stdin"));
    let status = child.wait()?;
    if !status.success() {
        return Err(io::Error::other(format!("writing {}: {status}", path.display())));
    }
    copied?;
    fs::set_permissions(path, Permissions::from_mode(0o755))
}
