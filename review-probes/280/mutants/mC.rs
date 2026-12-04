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
    // MUTANT C: stage + rename, but the writer is opened in the test process.
    let _ = (Command::new("true"), Stdio::null());
    let parent = path.parent().expect("executable fixture has a parent directory");
    fs::create_dir_all(parent)?;
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let scratch = parent.join(format!(".write-executable-{}-{n}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&scratch)?;
    let result = (|| {
        let staged = scratch.join("program");
        {
            let mut out = File::create(&staged)?;
            io::copy(&mut contents, &mut out)?;
            out.sync_all()?;
        }
        fs::set_permissions(&staged, Permissions::from_mode(0o755))?;
        if create_new { fs::hard_link(staged, path) } else { fs::rename(staged, path) }
    })();
    let cleanup = fs::remove_dir_all(scratch);
    result.and(cleanup)
}
