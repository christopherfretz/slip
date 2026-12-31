//! The options of the one pass, and who judges it (`docs/wp/WP-1020.md`).
//!
//! `slip migrate run` searches one plan, in a closed world, and the front end's
//! outcome digest judges each reader (`spec/landed/migrate/WP-984.md`). No
//! compiler is asked. A test in which the digest and the comparison of the
//! compiled code do not say the same stays with the compiler for now:
//! [`by_compiler`].

use std::cell::Cell;
use std::ffi::OsString;

/// One pass that the outcome digest judges.
pub(super) const ONE_PASS: &[&str] = &["--judged-control", "--outcome-digest", "only"];

thread_local! {
    static BY_COMPILER: Cell<bool> = const { Cell::new(false) };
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

/// `--back-out` for the runs of this thread, which are no one pass: the comparison of the
/// compiled code judges them, as before.
#[must_use = "it ends when it is dropped"]
pub(super) fn back_out_by_compiler() -> (super::back_out::BackOut, ByCompiler) {
    (super::back_out::back_out(), by_compiler())
}

/// `args`, without the digest's two words of [`ONE_PASS`] if the compiler judges.
pub(super) fn given(args: &[OsString]) -> Vec<OsString> {
    let mut args = args.to_vec();
    let at = args.windows(ONE_PASS.len()).position(|words| words == ONE_PASS);
    if let Some(at) = at.filter(|_| BY_COMPILER.get()) {
        args.drain(at + 1..at + ONE_PASS.len());
    }
    args
}
