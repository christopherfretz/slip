//! The facts of the fresh-name rule from the front end's records
//! (`spec/landed/verify/WP-948.md`), over the image of a rename of `A` to
//! `B`. Work package WP-948.

use slip_kiln::fresh_name::{Rename, facts};
use slip_kiln::snippet::{Extra, Parsed, Snippet, parse_with, parse_with_tables};
use slip_model::fresh_name::{FreshCondition, FreshName, FreshState};

/// The facts of `text`, in which each `B` marked as `B$` is a token of the
/// rename (the `$` is taken out).
fn facts_with(text: &str, std: &str, extra: &Extra<'_>) -> FreshName {
    facts_of(text, std, extra, false)
}

/// The same for the rename of a namespace (WP-998).
fn of_namespace(text: &str) -> FreshName {
    facts_of(text, "c++20", &Extra::default(), true)
}

fn facts_of(text: &str, std: &str, extra: &Extra<'_>, namespace: bool) -> FreshName {
    let (mut clean, mut wrote) = (String::new(), Vec::new());
    for part in text.split_inclusive('$') {
        clean.push_str(part.trim_end_matches('$'));
        if part.ends_with('$') {
            let hi = clean.len() as u64;
            wrote.push((hi - 1, hi));
        }
    }
    let files = [("t.cpp", clean.as_str())];
    let snippet = Snippet { files: &files, main: "t.cpp", include: &[], std };
    parse_with_tables(&snippet, extra, |p: &Parsed<'_>| {
        let written = |_: &[u8], lo: u64, hi: u64| wrote.contains(&(lo, hi));
        facts(p.unit(), &Rename { was: "A", now: "B", namespace, wrote: &written })
    })
    .unwrap()
}

fn of(text: &str) -> FreshName {
    facts_with(text, "c++20", &Extra::default())
}

/// The facts of the last of `files` for a rename of `was` to `now` that wrote
/// no token; the headers are in `inc`, a directory of the search path.
fn named(files: &[(&str, &str)], was: &str, now: &str, extra: &Extra<'_>) -> FreshName {
    let main = files.last().unwrap().0;
    let snippet = Snippet { files, main, include: &["inc"], std: "c++20" };
    let rename = Rename { was, now, namespace: false, wrote: &|_, _, _| false };
    parse_with_tables(&snippet, extra, |p| facts(p.unit(), &rename)).unwrap()
}

/// The condition fails for `why`, first at `line:column`.
#[track_caller]
fn fails(c: &FreshCondition, why: &str, name: &str, (line, column): (u64, u64)) {
    assert_eq!(c.state, FreshState::Fails, "{c:?}");
    assert_eq!((c.why.as_str(), c.name.as_str()), (why, name), "{c:?}");
    assert_eq!((c.line, c.column), (line, column), "{c:?}");
}

/// The token is read as the operand of `__has_attribute`, `records` fails, and
/// section 3 of the spec does not list the case. It passes today.
#[test]
fn zz_wp1086_an_operand_that_section_3_does_not_list() {
    let f = of("#define H __has_attribute\nint v = H(A);\n");
    let untold = "the preprocessing record does not say what became of the name";
    fails(&f.records, untold, "A", (2, 11));
}
