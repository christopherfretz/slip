//! Tests of what a run does after a judgment rejected an image. Since WP-942 the
//! judged control ends there, and it goes on as these tests say only with
//! `--back-out` (`spec/landed/migrate/WP-942.md` §4).

use std::cell::Cell;
use std::ffi::OsString;

thread_local! {
    static BACK_OUT: Cell<bool> = const { Cell::new(false) };
}

/// While it lives, each run with `--judged-control` that this thread makes has
/// `--back-out` too.
#[must_use = "it ends when it is dropped"]
pub(super) struct BackOut(());

pub(super) fn back_out() -> BackOut {
    assert!(!BACK_OUT.replace(true), "it is on already");
    BackOut(())
}

impl Drop for BackOut {
    fn drop(&mut self) {
        BACK_OUT.set(false);
    }
}

/// [`given`] for a test that starts the command itself.
pub(super) fn add_to(command: &mut std::process::Command) {
    let args: Vec<_> = command.get_args().map(OsString::from).collect();
    command.args(&given(&args)[args.len()..]);
}

/// `args` with the option, if it is on and the run has a judged control.
pub(super) fn given(args: &[OsString]) -> Vec<OsString> {
    let judged = args.iter().any(|arg| arg == "--judged-control");
    let option = (BACK_OUT.get() && judged).then(|| "--back-out".into());
    args.iter().cloned().chain(option).collect()
}
