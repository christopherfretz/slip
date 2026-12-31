//! The options of the one pass, and who judges it (`docs/wp/WP-1020.md`).
//!
//! `slip migrate run` searches one plan, in a closed world, and the front end's
//! outcome digest judges each reader (`spec/landed/migrate/WP-984.md`). No
//! compiler is asked. A test in which the digest and the comparison of the
//! compiled code do not say the same stays with the compiler for now:
//! [`by_compiler`]. A module whose helpers give `--judged-control` alone says it for each
//! test instead that the digest judges: [`by_digest`].

use std::cell::Cell;
use std::ffi::OsString;

/// One pass that the outcome digest judges.
pub(super) const ONE_PASS: &[&str] = &["--judged-control", "--outcome-digest", "only"];

thread_local! {
    static BY_COMPILER: Cell<bool> = const { Cell::new(false) };
    static BY_DIGEST: Cell<bool> = const { Cell::new(false) };
}

/// While it lives, the runs with [`ONE_PASS`] that this thread makes are judged by
/// the comparison of the compiled code.
#[must_use = "it ends when it is dropped"]
pub(super) struct ByCompiler(());

pub(super) fn by_compiler() -> ByCompiler {
    assert!(!BY_COMPILER.replace(true), "it is on already");
    ByCompiler(())
}

impl Drop for ByCompiler {
    fn drop(&mut self) {
        BY_COMPILER.set(false);
    }
}

/// While it lives, the runs of this thread with `--judged-control` that do not say who
/// judges are runs with [`ONE_PASS`]. A run with `--records-only` asks no judge and stays
/// as it is.
#[must_use = "it ends when it is dropped"]
pub(super) struct ByDigest(());

pub(super) fn by_digest() -> ByDigest {
    assert!(!BY_DIGEST.replace(true), "it is on already");
    ByDigest(())
}

impl Drop for ByDigest {
    fn drop(&mut self) {
        BY_DIGEST.set(false);
    }
}

/// `args`, without the digest's two words of [`ONE_PASS`] if the compiler judges, and with
/// them if the digest does and the run does not say who.
pub(super) fn given(args: &[OsString]) -> Vec<OsString> {
    let mut args = args.to_vec();
    let has = |option: &str| args.iter().any(|arg| arg == option);
    if BY_DIGEST.get() && !has("--outcome-digest") && !has("--records-only") {
        let at = args.iter().position(|arg| arg == ONE_PASS[0]);
        if let Some(at) = at {
            args.splice(at + 1..at + 1, ONE_PASS[1..].iter().map(OsString::from));
        }
    }
    let at = args.windows(ONE_PASS.len()).position(|words| words == ONE_PASS);
    if let Some(at) = at.filter(|_| BY_COMPILER.get()) {
        args.drain(at + 1..at + ONE_PASS.len());
    }
    args
}
