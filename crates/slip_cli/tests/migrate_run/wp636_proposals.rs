//! WP-636. How the programs of `wp603_proposals.rs` end that a judgment
//! rejects: what stays, with the printed cause, and what the program returns
//! before and after, with Clang, GCC 14 and GCC 13. All ran as C++20, and
//! `taken-call` and `later` as C++17 and C++23 too. Where the rest is published
//! [`PUBLISHED`] has every unit that stays and every unit that moves. Where the
//! run is still rejected [`REJECTED`] has the row, and the unit that would have
//! to stay (WP-694).
use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::{Then, causes, control, first_answer, parts, rejection, same_value};
use super::{get_field, get_str, get_u64};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// The run that has only the judgments of the first search, and how it stops:
/// with the rejection of that search. [`ENDS`] has the end of the full run.
/// A program that is not there has nothing that can stay, so its first search
/// is the whole run.
pub(super) fn first_run(
    standard: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
) -> (Run, &'static str) {
    let flags = [&*format!("-std={standard}")];
    let sides = RefCell::new(BTreeMap::new());
    let migrate = |rounds: u64, mark: &str, policy: &str| {
        let tag = format!("{tag}-{mark}");
        migrate_limited(&rounds.to_string(), &flags, &tag, main, extra, policy, options)
    };
    let judge = |rounds: u64, mark: &str| {
        let run = migrate(rounds, mark, policy);
        let unpublished = control(&run.summary).get("unpublished").map(rejection);
        sides.borrow_mut().insert(mark.to_owned(), (stayers(&run), unpublished));
        run
    };
    let name = tag.strip_prefix("wp603-").unwrap();
    let name = name.strip_suffix(&format!("-{standard}")).unwrap_or(name);
    if let Some((_, then)) = ENDS.iter().find(|(program, _)| *program == name) {
        let first = first_answer(standard, then, parts, judge);
        // Every unit stays in the run that ends with the rejection.
        let sides = sides.into_inner();
        let (((all, _), _), ((stay, count), row)) = (&sides["first"], &sides["stays"]);
        let moves: BTreeSet<_> = all.difference(stay).map(String::as_str).collect();
        let published = PUBLISHED.iter().find(|(program, ..)| *program == name);
        assert_eq!(published.is_some(), then.stop == "refusal_free", "{tag}");
        if let Some((_, stays, moving)) = published {
            assert!(stay.iter().map(String::as_str).eq(stays.iter().copied()), "{tag}: {stay:?}");
            assert_eq!(moves, moving.iter().copied().collect(), "{tag}");
            assert_eq!(moves.len() as u64, *count, "{tag}");
        }
        let rejected = REJECTED.iter().find(|(program, ..)| *program == name);
        assert_eq!(rejected.is_some(), then.stop == "rejected", "{tag}");
        if let Some((_, target, moving, last)) = rejected {
            assert_eq!(*row, Some(BTreeSet::from([last.map(str::to_owned)])), "{tag}");
            let cured = migrate(40, "cured", &format!("{policy}stay {target}\n"));
            assert_eq!(cured.stop(), "refusal_free", "{tag}: {:?}", cured.summary);
            assert_eq!(stayers(&cured), (BTreeSet::from([(*target).to_owned()]), 1), "{tag}");
            assert!(all.contains(*target) && all.contains(*moving) && all.len() == 2, "{tag}");
            same_value(standard, &cured.root, &cured.summary, then.value);
        }
        return (first, "budget_exhausted");
    }
    let run = judge(40, "only");
    let stays = causes(&run.root, &run.summary);
    assert!(stays.is_empty(), "{tag}: {} {stays:?}", run.stop());
    let stop = if run.stop() == "gate_rejected" { "gate_rejected" } else { "rejected" };
    (run, stop)
}

/// The names of the units that stay, and how many move.
fn stayers(run: &Run) -> (BTreeSet<String>, u64) {
    let census = get_field(&run.summary, "stayer_census").unwrap();
    let names = rows(census, "rows").iter().map(|row| get_str(row, "name").unwrap().to_owned());
    (names.collect(), get_u64(census, "movers").unwrap())
}

/// What stays and what moves, also by the policy of the program.
const PUBLISHED: &[(&str, &[&str], &[&str])] = &[
    (
        "directive-taken-global-namespace-in-a-kept-block",
        &["llvm::R", "llvm::only()", "llvm::run()", "llvm::yaml::K0", "llvm::yaml::pick(long)"],
        &HEADERS,
    ),
    (
        "directive-taken-global-namespace-in-a-kept-function",
        &["llvm::run()", "llvm::yaml::K0", "llvm::yaml::pick(long)"],
        &HEADERS,
    ),
    (
        "directive-taken-nothing-to-find",
        &["llvm::R", "llvm::only()", "llvm::run()", "llvm::yaml::K0", "llvm::yaml::pick(long)"],
        &HEADERS,
    ),
    ("limits-one-bad-unit-of-two", &["llvm::pick"], &["llvm::free_one(int)"]),
    ("argument-taken-variable", &["llvm::is_contained"], &["llvm::V"]),
];

/// What `a.h` and `b.h` of the directive programs declare.
const HEADERS: [&str; 23] = [
    "llvm::A0",
    "llvm::A1",
    "llvm::A2",
    "llvm::A3",
    "llvm::A4",
    "llvm::A5",
    "llvm::A6",
    "llvm::A7",
    "llvm::A8",
    "llvm::A9",
    "llvm::yaml::Y0",
    "llvm::yaml::Y1",
    "llvm::yaml::Y2",
    "llvm::yaml::Y3",
    "llvm::yaml::Y4",
    "llvm::yaml::Y5",
    "llvm::yaml::Y6",
    "llvm::yaml::Y7",
    "llvm::yaml::Y8",
    "llvm::yaml::Y9",
    "llvm::yaml::Seq",
    "llvm::yaml::Seq<int>",
    "llvm::L0",
];

/// STATED LIMIT, not wanted behaviour (WP-694). The unit with the rejected name
/// stays, or its file does. What does harm is the entity that the name denotes,
/// and that still moves with its header. The run ends with the row given here.
/// If a policy line keeps that entity (the first name), the other unit moves
/// and the image is right.
const REJECTED: &[(&str, &str, &str, [&str; 4])] = &[
    // WP-694. Cured by hand: `stay llvm::Intrinsic::ID`.
    (
        "limits-kept-constant",
        "llvm::Intrinsic::ID",
        "llvm::spare",
        ["m.cpp", "diagnostic", "", "no member named 'first' in namespace 'llvm::Intrinsic'"],
    ),
    // WP-694. Cured by hand: `stay llvm::is_contained`.
    (
        "argument-taken-better-overload",
        "llvm::is_contained",
        "llvm::V",
        ["m.cpp", "finding", "Changed", ""],
    ),
    // WP-694. Cured by hand: `stay llvm::is_contained`.
    (
        "argument-taken-better-overload-uninstantiated",
        "llvm::is_contained",
        "llvm::V",
        ["m.cpp", "finding", "Changed", ""],
    ),
    // WP-694. Cured by hand: `stay llvm::is_contained`.
    (
        "argument-taken-function",
        "llvm::is_contained",
        "llvm::V",
        ["m.cpp", "finding", "Changed", ""],
    ),
    // WP-694. Cured by hand: `stay llvm::is_contained`.
    (
        "argument-taken-using-declaration",
        "llvm::is_contained",
        "llvm::V",
        ["m.cpp", "finding", "Changed", ""],
    ),
    // WP-694. Cured by hand: `stay llvm::is_contained`.
    (
        "argument-taken-one-of-two-readers",
        "llvm::is_contained",
        "llvm::V",
        ["k.cpp", "finding", "Changed", ""],
    ),
];

const ENDS: &[(&str, Then)] = &[
    // The rest is published.
    (
        "directive-taken-global-namespace-in-a-kept-block",
        Then {
            stop: "refusal_free",
            stays: &["finding: Added: all of m.cpp: llvm::R; llvm::run(); llvm::yaml::pick(long)"],
            value: 0,
        },
    ),
    (
        "limits-one-bad-unit-of-two",
        Then {
            stop: "refusal_free",
            stays: &["finding: Changed: all of m.cpp: llvm::pick"],
            value: 1,
        },
    ),
    (
        "directive-taken-global-namespace-in-a-kept-function",
        Then {
            stop: "refusal_free",
            stays: &["finding: Added: all of m.cpp: llvm::yaml::pick(long)"],
            value: 0,
        },
    ),
    (
        "directive-taken-nothing-to-find",
        Then {
            stop: "refusal_free",
            stays: &[
                "diagnostic: expected namespace name: all of m.cpp: llvm::R; llvm::run(); llvm::yaml::pick(long)",
            ],
            value: 0,
        },
    ),
    (
        "argument-taken-variable",
        Then { stop: "refusal_free", stays: &["diagnostic: llvm::is_contained"], value: 0 },
    ),
    // Nothing else moves.
    (
        "position-control-call",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick(int)"],
            value: 1,
        },
    ),
    (
        "placed-taken-shared-body",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick; llvm::wrap(int)"],
            value: 11,
        },
    ),
    (
        "taken-call-used",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::all; llvm::each; llvm::one"],
            value: 0,
        },
    ),
    (
        "placed-taken-nested-macros",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick"],
            value: 1,
        },
    ),
    (
        "later-local-rejected",
        Then {
            stop: "base_verified",
            stays: &["unverified: DerivedChanged: all of m.cpp: llvm::W; llvm::pick"],
            value: 1,
        },
    ),
    (
        "limits-row-behind-a-template-argument",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::n"],
            value: 1,
        },
    ),
    (
        "placed-taken-pasted-token",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick"],
            value: 1,
        },
    ),
    (
        "writes-import-body-names-two-things",
        Then {
            stop: "base_verified",
            stays: &["diagnostic: use of undeclared identifier 'llvm': all of m.cpp: llvm::pick"],
            value: 77,
        },
    ),
    (
        "limits-row-in-a-trailing-return-type",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick"],
            value: 3,
        },
    ),
    (
        "writes-import-body-names-two-things-uninstantiated",
        Then {
            stop: "base_verified",
            stays: &["diagnostic: use of undeclared identifier 'llvm': all of m.cpp: llvm::pick"],
            value: 0,
        },
    ),
    (
        "placed-taken-stringized-token",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick; llvm::zero()"],
            value: 1,
        },
    ),
    (
        "taken-call-never-instantiated",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::all; llvm::each; llvm::one"],
            value: 0,
        },
    ),
    (
        "limits-row-at-the-operator-of-the-body",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick"],
            value: 4,
        },
    ),
    (
        "placed-taken-used-twice",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick"],
            value: 2,
        },
    ),
    (
        "later-result-rejected",
        Then {
            stop: "base_verified",
            stays: &["unverified: DerivedChanged: all of m.cpp: llvm::W; llvm::pick"],
            value: 1,
        },
    ),
    (
        "limits-stringized-argument",
        Then {
            stop: "base_verified",
            stays: &["diagnostic: use of undeclared identifier 'llvm': all of m.cpp: llvm::pick"],
            value: 1,
        },
    ),
    (
        "argument-taken-rooted-only",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick"],
            value: 1,
        },
    ),
    (
        "argument-taken-rooted-only-uninstantiated",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick"],
            value: 0,
        },
    ),
    (
        "argument-taken-macro-named-like-the-new-root",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick"],
            value: 1,
        },
    ),
    (
        "argument-taken-macro-named-like-the-new-root-uninstantiated",
        Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: llvm::pick"],
            value: 1,
        },
    ),
    (
        "position-control-dependent-call",
        Then {
            stop: "base_verified",
            stays: &["unverified: DerivedChanged: all of m.cpp: llvm::pick"],
            value: 1,
        },
    ),
    (
        "position-control-builtin-as-the-default-argument-of-another-call",
        Then {
            stop: "base_verified",
            stays: &["unverified: DerivedChanged: all of m.cpp: llvm::pick"],
            value: 59,
        },
    ),
    (
        "position-control-location",
        Then {
            stop: "base_verified",
            stays: &["unverified: DerivedChanged: all of m.cpp: llvm::here; llvm::pick"],
            value: 53,
        },
    ),
    // Still rejected: [`REJECTED`].
    (
        "limits-kept-constant",
        Then {
            stop: "rejected",
            stays: &[
                "diagnostic: no member named 'first' in namespace 'llvm::Intrinsic': all of m.cpp: llvm::spare",
            ],
            value: 0,
        },
    ),
    (
        "argument-taken-better-overload",
        Then { stop: "rejected", stays: &["finding: llvm::V"], value: 0 },
    ),
    (
        "argument-taken-better-overload-uninstantiated",
        Then { stop: "rejected", stays: &["finding: llvm::V"], value: 0 },
    ),
    ("argument-taken-function", Then { stop: "rejected", stays: &["finding: llvm::V"], value: 0 }),
    (
        "argument-taken-using-declaration",
        Then { stop: "rejected", stays: &["finding: llvm::V"], value: 0 },
    ),
    (
        "argument-taken-one-of-two-readers",
        Then { stop: "rejected", stays: &["finding: llvm::V"], value: 0 },
    ),
];
