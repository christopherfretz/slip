//! Tests of something else whose image the comparison of the compiled programs
//! refuses (WP-713 §4, §8).
//!
//! What such a test says about verify, the ladders and the engine still holds
//! for the image, but no run publishes it by itself. So each run of the test
//! first has to end with the refusal, for the reason that the test names. Then
//! the same run is made again from nothing, with `--publish-unconfirmed` for
//! exactly the readers that were refused, and the test judges that image.

use std::cell::RefCell;
use std::collections::BTreeSet;

use super::*;

/// WP-713 §4: only texts differ, and one of them is not that of a printed argument.
pub(super) const TEXTS: &str = "and a changed text is not accepted yet";
/// WP-713 §5: the compiler of the database, Clang 19, has no reflection.
pub(super) const NO_REFLECTION: &str = "source: does not compile";
/// WP-713 §5: the compiler of the database rejects the image.
pub(super) const REJECTED_IMAGE: &str = "image: does not compile";

struct Expected {
    reason: &'static str,
    /// Each run that was refused: its directory and options, and whether the
    /// same run without the refusal publishes an image.
    runs: Vec<String>,
}

thread_local! {
    static EXPECTED: RefCell<Option<Expected>> = const { RefCell::new(None) };
}

/// While it lives, the runs that this thread makes with [`run_slip_env`] may be
/// refused for its reason. [`Refused::runs`] ends it.
#[must_use = "`runs` says how many runs are refused"]
pub(super) struct Refused(&'static str);

pub(super) fn refused_for(reason: &'static str) -> Refused {
    let before = EXPECTED.replace(Some(Expected { reason, runs: Vec::new() }));
    assert!(before.is_none(), "one reason at a time");
    Refused(reason)
}

impl Refused {
    /// `count` runs were refused, and all others were not.
    pub(super) fn runs(self, count: usize) {
        let runs = EXPECTED.take().unwrap().runs;
        assert_eq!(runs.len(), count, "refused, {}: {runs:#?}", self.0);
    }
}

impl Drop for Refused {
    fn drop(&mut self) {
        let open = EXPECTED.take().is_some();
        assert!(!open || std::thread::panicking(), "`runs` was not called");
    }
}

/// `once`, and where the expected refusal ends it, once more as told above.
pub(super) fn run(
    args: &[OsString],
    once: impl Fn(&[OsString]) -> (i32, String, String),
) -> (i32, String, String) {
    let reason = EXPECTED.with_borrow(|e| e.as_ref().map(|e| e.reason));
    let migrates = args.starts_with(&os(&["migrate", "run"]));
    let Some(reason) = reason.filter(|_| migrates) else { return once(args) };
    let path = |flag: &str| {
        let at = args.iter().position(|arg| arg == flag)?;
        Some(PathBuf::from(&args[at + 1]))
    };
    let written = ["--store", "--patch", "--vfs", "--declared", "--summary"].map(path);
    let written: Vec<_> = written.into_iter().flatten().collect();
    assert!(!written.iter().any(|file| file.exists()), "a run from nothing: {written:?}");
    let summary = path("--summary").expect("a summary says what is refused");
    let mut released = BTreeSet::new();
    let mut said = once(args);
    loop {
        // A run that stops early writes none.
        let Ok(raw) = fs::read(&summary) else { return said };
        let doc = json::parse(&raw).unwrap();
        let refused = get_field(&doc, "unconfirmed").and_then(Value::as_array);
        let refused = refused.into_iter().flatten();
        let refused = refused.filter(|row| get_str(row, "reason").unwrap().contains(reason));
        let options: Vec<_> = refused.map(|row| get_str(row, "release").unwrap()).collect();
        if options.iter().all(|option| released.contains(*option)) {
            break;
        }
        released.extend(options.into_iter().map(str::to_owned));
        for file in written.iter().filter(|file| file.exists()) {
            let mut kept = file.clone().into_os_string();
            kept.push(format!(".refused-{}", released.len()));
            fs::rename(file, kept).unwrap();
        }
        let again: Vec<_> = args.iter().cloned().chain(released.iter().map(Into::into)).collect();
        said = once(&again);
    }
    if released.is_empty() {
        return said;
    }
    let mode = |arg: &&OsString| *arg == "--judged-control" || *arg == "--site-ladders";
    let mode = args.iter().find(mode).map_or("", |arg| arg.to_str().unwrap());
    let edits = path("--patch").and_then(|file| fs::read(file).ok()).unwrap_or_default();
    let end = if edits.is_empty() { "publishes nothing" } else { "publishes" };
    let run = format!("{} {mode}: {end}", summary.parent().unwrap().display());
    // Shown for a test that fails, and with `--nocapture`.
    let test = std::thread::current().name().unwrap_or_default().to_owned();
    eprintln!("{test} refused, {reason}: {run}");
    EXPECTED.with_borrow_mut(|e| e.as_mut().unwrap().runs.push(run));
    // 5: something is published that was not confirmed, as asked.
    if said.0 == 5 {
        said.0 = 0;
    }
    said
}
