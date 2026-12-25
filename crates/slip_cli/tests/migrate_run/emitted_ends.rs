//! How a run ends whose wrong image verify accepts and the comparison of the
//! emitted code refuses (`spec/landed/migrate/WP-713.md`), for the programs
//! of the other files. The ordinary mode has no comparison.

use super::wp463_ladders::rows;
use super::*;

/// The comparison refused an image of the one reader of the run, which is
/// `now` as said. Its reason has each of `names`. They are the names of
/// entities and no instructions, for those differ between machines.
pub(super) fn doubted(tag: &str, summary: &Value, now: &str, names: &[&str]) {
    let [reader] = rows(summary, "unconfirmed") else { panic!("{tag}: {summary:?}") };
    let of = |key| get_str(reader, key).unwrap();
    assert_eq!(of("now"), now, "{tag}");
    let why = format!("{}, first at `{}`", of("reason"), of("first"));
    let how =
        ["the compiler emits something else: ", "what the compiler emits cannot be compared: "];
    assert!(how.iter().any(|how| why.starts_with(how)), "{tag}: {why}");
    for name in names {
        assert!(why.contains(name), "{tag}: no {name:?} in {why}");
    }
}

/// Nothing is published, and the comparison is the reason. The site ladders
/// stop at the reader. In the judged engine all of it stays. A helper that
/// builds the image of a run then builds the sources again.
pub(super) fn refused(tag: &str, summary: &Value, patch: &str, options: &[&str], names: &[&str]) {
    let judged = options.contains(&"--judged-control");
    let (stop, now) =
        if judged { ("base_verified", "unchanged") } else { ("reader_not_accepted", "refused") };
    assert_eq!((get_str(summary, "stop_reason"), patch), (Some(stop), ""), "{tag}");
    if judged {
        let census = get_field(summary, "stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(0), "{tag}");
    }
    doubted(tag, summary, now, names);
}

/// What the comparison says when the code at the start or the end of the
/// program runs in another order.
pub(super) const ORDER: &[&str] = &["the initialisers run in another order"];
