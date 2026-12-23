//! Records the commit of a release build (`SLIP_COMMIT`), so that the numbers
//! of `slip census start-up` name the sources they come from
//! (`spec/landed/exec/WP-651.md` §4). A debug build does not record it: each
//! commit would compile this crate again.
#![forbid(unsafe_code)]
#![allow(clippy::disallowed_methods, reason = "the build script asks Git for the commit")]

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let release = std::env::var("PROFILE").is_ok_and(|p| p == "release");
    let commit = release.then(head).flatten();
    println!("cargo:rustc-env=SLIP_COMMIT={}", commit.as_deref().unwrap_or("not recorded"));
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    (out.status.success() && !text.is_empty()).then(|| text.to_owned())
}

/// The commit of the checkout, and `cargo:rerun-if-changed` for the files
/// that change with it. `None` without one of its own, as in an unpacked
/// archive.
fn head() -> Option<String> {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR")?);
    let root = manifest.parent()?.parent()?;
    let top = git(root, &["rev-parse", "--show-toplevel"])?;
    if std::fs::canonicalize(top).ok()? != std::fs::canonicalize(root).ok()? {
        return None;
    }
    let mut names = vec!["HEAD".to_owned(), "packed-refs".to_owned()];
    names.extend(git(root, &["symbolic-ref", "-q", "HEAD"]));
    for name in &names {
        let path = git(root, &["rev-parse", "--path-format=absolute", "--git-path", name]);
        if let Some(path) = path.filter(|p| Path::new(p).is_file()) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    git(root, &["rev-parse", "HEAD"])
}
