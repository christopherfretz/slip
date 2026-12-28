//! WP-636. How the programs of `wp603_proposals.rs` end that a judgment
//! rejects: what stays, with the printed cause, and what the program returns
//! before and after, with Clang, GCC 14 and GCC 13. All ran as C++20, and
//! `taken-call` and `later` as C++17 and C++23 too. Where the rest is published
//! [`PUBLISHED`] has every unit that stays and every unit that moves. Where the
//! run is still rejected [`REJECTED`] has the row, and the unit that would have
//! to stay (WP-694).
use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::{Then, causes, first_answer, first_search, parts, same_value};
use super::{get_field, get_str, get_u64};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// The run that has only the judgments of the first search, and how it stops:
/// with the rejection of that search. [`ENDS`] has the end of the full run.
/// A program that is not there has no rejected reader, so nothing stays for it.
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
        sides.borrow_mut().insert(mark.to_owned(), stayers(&run));
        run
    };
    let name = tag.strip_prefix("wp603-").unwrap();
    let name = name.strip_suffix(&format!("-{standard}")).unwrap_or(name);
    if let Some((_, then)) = ENDS.iter().find(|(program, _)| *program == name) {
        let first = first_answer(standard, then, parts, judge);
        // Every unit stays in the run that ends with the rejection.
        let sides = sides.into_inner();
        let ((all, _), (stay, count)) = (&sides["first"], &sides["stays"]);
        let moves: BTreeSet<_> = all.difference(stay).map(String::as_str).collect();
        let published = PUBLISHED.iter().find(|(program, ..)| *program == name);
        assert_eq!(published.is_some(), then.stop == "refusal_free", "{tag}");
        if let Some((_, stays, moving)) = published {
            assert!(stay.iter().map(String::as_str).eq(stays.iter().copied()), "{tag}: {stay:?}");
            assert_eq!(moves, moving.iter().copied().collect(), "{tag}");
            assert_eq!(moves.len() as u64, *count, "{tag}");
        }
        if let Some((_, target, moving)) = CURED.iter().find(|(program, ..)| *program == name) {
            let cured = migrate(40, "cured", &format!("{policy}stay {target}\n"));
            assert_eq!(cured.stop(), "refusal_free", "{tag}: {:?}", cured.summary);
            assert_eq!(stayers(&cured), (BTreeSet::from([(*target).to_owned()]), 1), "{tag}");
            assert!(all.contains(*target) && all.contains(*moving) && all.len() == 2, "{tag}");
            same_value(standard, &cured.root, &cured.summary, then.value);
        }
        return (first, "budget_exhausted");
    }
    if let Some((_, then)) = BY_THE_GATE.iter().find(|(program, _)| *program == name) {
        let all = judge(40, "stays");
        assert_eq!((all.stop(), causes(&all.root, &all.summary)), (then.stop, owned(then.stays)));
        same_value(standard, &all.root, &all.summary, then.value);
        return (judge(first_search(&all.summary), "first"), "gate_rejected");
    }
    let run = judge(40, "only");
    let stays = causes(&run.root, &run.summary);
    assert!(stays.is_empty(), "{tag}: {} {stays:?}", run.stop());
    (run, "gate_rejected")
}

fn owned(stays: &[&str]) -> Vec<String> {
    stays.iter().map(|&stay| stay.to_owned()).collect()
}

/// Every reader accepts the first image, and the gate refuses it for a name
/// that is wrong for one of them. What that name says stays (WP-884).
const BY_THE_GATE: &[(&str, Then)] = &[(
    "keeps-entity-second-overload-in-one-reader",
    Then {
        stop: "refusal_free",
        stays: &["refuted_name: llvm::detail::Take(int); refuted_name: llvm::detail::Take(long)"],
        value: 9,
    },
)];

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
    ("keeps-entity-function", &["llvm::detail::Take(long)"], &["llvm::detail::Q"]),
    ("keeps-entity-template", &["llvm::detail::Take(long)"], &["llvm::detail::Q"]),
    ("keeps-entity-dependent-call", &["llvm::detail::Take(long)"], &["llvm::detail::Q"]),
    ("keeps-entity-read-only-competitor", &["llvm::detail::Take(long)"], &["llvm::detail::Q"]),
    ("keeps-entity-one-of-two-readers", &["llvm::detail::Take(long)"], &["llvm::detail::Q"]),
    (
        "keeps-entity-one-of-two-readers-uninstantiated",
        &["llvm::detail::Take(long)"],
        &["llvm::detail::Q"],
    ),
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
/// and that stays only with all that the reader reads, so nothing moves. If a
/// policy line keeps that entity (the first name), the other unit moves and the
/// image is right.
const CURED: &[(&str, &str, &str)] = &[
    ("limits-kept-constant", "llvm::Intrinsic::ID", "llvm::spare"),
    ("argument-taken-better-overload", "llvm::is_contained", "llvm::V"),
    ("argument-taken-better-overload-uninstantiated", "llvm::is_contained", "llvm::V"),
    ("argument-taken-function", "llvm::is_contained", "llvm::V"),
    ("argument-taken-using-declaration", "llvm::is_contained", "llvm::V"),
    ("argument-taken-one-of-two-readers", "llvm::is_contained", "llvm::V"),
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
            stays: &["refuted_name: llvm::all; refuted_name: llvm::each; refuted_name: llvm::one"],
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
            stays: &["finding: DerivedChanged: all of m.cpp: llvm::W; llvm::pick"],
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
            stays: &["refuted_name: llvm::all; refuted_name: llvm::each; refuted_name: llvm::one"],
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
            stays: &["finding: DerivedChanged: all of m.cpp: llvm::W; llvm::pick"],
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
        Then { stop: "base_verified", stays: &["refuted_name: llvm::pick"], value: 1 },
    ),
    (
        "argument-taken-rooted-only-uninstantiated",
        Then { stop: "base_verified", stays: &["refuted_name: llvm::pick"], value: 0 },
    ),
    (
        "argument-taken-macro-named-like-the-new-root",
        Then { stop: "base_verified", stays: &["refuted_name: llvm::pick"], value: 1 },
    ),
    (
        "argument-taken-macro-named-like-the-new-root-uninstantiated",
        Then { stop: "base_verified", stays: &["refuted_name: llvm::pick"], value: 1 },
    ),
    (
        "position-control-dependent-call",
        Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: llvm::pick"],
            value: 1,
        },
    ),
    (
        "position-control-builtin-as-the-default-argument-of-another-call",
        Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: llvm::pick"],
            value: 59,
        },
    ),
    (
        "position-control-location",
        Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: llvm::here; llvm::pick"],
            value: 53,
        },
    ),
    // Nothing else moves, since all that the reader reads stays.
    (
        "body-taken-variable",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: redefinition of 'detail' as different kind of symbol: all that m.cpp reads: llvm::detail::Q; llvm::detail::Take(long)",
            ],
            value: 3,
        },
    ),
    (
        "body-taken-alias",
        Then {
            stop: "base_verified",
            stays: &[
                "refuted_name: llvm::detail::Take(long)",
                "diagnostic: redefinition of 'detail' as different kind of symbol: all that m.cpp reads: llvm::detail::Q",
            ],
            value: 3,
        },
    ),
    (
        "keeps-entity-function",
        Then { stop: "refusal_free", stays: &["refuted_name: llvm::detail::Take(long)"], value: 3 },
    ),
    (
        "keeps-entity-template",
        Then { stop: "refusal_free", stays: &["refuted_name: llvm::detail::Take(long)"], value: 3 },
    ),
    (
        "keeps-entity-dependent-call",
        Then { stop: "refusal_free", stays: &["refuted_name: llvm::detail::Take(long)"], value: 3 },
    ),
    (
        "keeps-entity-read-only-competitor",
        Then { stop: "refusal_free", stays: &["refuted_name: llvm::detail::Take(long)"], value: 3 },
    ),
    (
        "keeps-entity-one-of-two-readers",
        Then {
            stop: "refusal_free",
            stays: &["refuted_name: llvm::detail::Take(long)"],
            value: 33,
        },
    ),
    (
        "keeps-entity-one-of-two-readers-uninstantiated",
        Then {
            stop: "refusal_free",
            stays: &["refuted_name: llvm::detail::Take(long)"],
            value: 33,
        },
    ),
    (
        "writes-import-macro-in-one-reader",
        Then {
            stop: "base_verified",
            stays: &[
                "finding: Changed: all that k.cpp reads: llvm::detail::Q; llvm::detail::Take(int)",
            ],
            value: 6,
        },
    ),
    (
        "writes-import-macro-defined-late",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: use of undeclared identifier 'llvm': all that m.cpp reads: llvm::detail::Q; llvm::detail::Take(int)",
            ],
            value: 3,
        },
    ),
    (
        "writes-import-body-names-a-base-class",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: use of undeclared identifier 'llvm': all that m.cpp reads: llvm::detail::H; llvm::detail::Q",
            ],
            value: 3,
        },
    ),
    (
        "writes-import-body-token-would-join-a-colon",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: use of undeclared identifier 'llvm': all that m.cpp reads: llvm::detail::Q; llvm::detail::Take(long)",
            ],
            value: 3,
        },
    ),
    (
        "writes-import-macro-parameter-named-like-the-new-root",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: use of undeclared identifier 'llvm': all that m.cpp reads: llvm::detail::Q; llvm::detail::Take(long)",
            ],
            value: 3,
        },
    ),
    (
        "argument-taken-better-overload",
        Then {
            stop: "base_verified",
            stays: &["finding: llvm::V", "refuted_name: llvm::is_contained"],
            value: 0,
        },
    ),
    (
        "argument-taken-better-overload-uninstantiated",
        Then {
            stop: "base_verified",
            stays: &["finding: llvm::V", "refuted_name: llvm::is_contained"],
            value: 0,
        },
    ),
    (
        "argument-taken-function",
        Then {
            stop: "base_verified",
            stays: &["finding: llvm::V", "refuted_name: llvm::is_contained"],
            value: 0,
        },
    ),
    (
        "argument-taken-using-declaration",
        Then {
            stop: "base_verified",
            stays: &["finding: llvm::V", "refuted_name: llvm::is_contained"],
            value: 0,
        },
    ),
    (
        "argument-taken-one-of-two-readers",
        Then {
            stop: "base_verified",
            stays: &["finding: llvm::V", "refuted_name: llvm::is_contained"],
            value: 0,
        },
    ),
    (
        "limits-literal-as-an-array",
        Then {
            stop: "base_verified",
            stays: &[
                "finding: Changed: all that m.cpp reads: llvm::detail::Q; llvm::detail::Take(int)",
            ],
            value: 25,
        },
    ),
    (
        "limits-literal-read-at-compile-time",
        Then {
            stop: "base_verified",
            stays: &[
                "finding: Changed: all that m.cpp reads: llvm::detail::Q; llvm::detail::Take(int)",
            ],
            value: 3,
        },
    ),
    (
        "limits-literal-with-a-pasted-prefix",
        Then {
            stop: "base_verified",
            stays: &[
                "finding: Changed: all that m.cpp reads: llvm::detail::Q; llvm::detail::Take(int)",
            ],
            value: 3,
        },
    ),
    (
        "limits-literal-size",
        Then {
            stop: "base_verified",
            stays: &[
                "finding: Changed: all that m.cpp reads: llvm::detail::Q; llvm::detail::Take(int)",
            ],
            value: 25,
        },
    ),
    (
        "limits-kept-constant",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: no member named 'first' in namespace 'llvm::Intrinsic': all of m.cpp: llvm::spare",
                "diagnostic: no member named 'first' in namespace 'llvm::Intrinsic': all that m.cpp reads: llvm::Intrinsic::ID",
            ],
            value: 0,
        },
    ),
    (
        "limits-body-writes-a-using-declaration",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: use of undeclared identifier 'llvm': all that m.cpp reads: llvm::detail::Q; llvm::detail::S",
            ],
            value: 3,
        },
    ),
    (
        "limits-body-writes-an-operator-name",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: use of undeclared identifier 'llvm': all that m.cpp reads: llvm::detail::O; llvm::detail::Q",
            ],
            value: 10,
        },
    ),
    (
        "limits-body-writes-the-qualifier-of-a-dependent-name",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: reference to 'detail' is ambiguous: all that m.cpp reads: llvm::detail::Q; llvm::detail::Tr",
            ],
            value: 4,
        },
    ),
    (
        "limits-macro-names-the-inner-namespace",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: use of undeclared identifier 'llvm': all that m.cpp reads: llvm::detail::Take(long)",
            ],
            value: 3,
        },
    ),
    (
        "limits-macro-opens-the-inner-namespace",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: reference to 'detail' is ambiguous: all that m.cpp reads: llvm::detail::Take(long)",
            ],
            value: 3,
        },
    ),
    (
        "limits-body-leaves-out-an-inline-namespace",
        Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: use of undeclared identifier 'llvm': all that m.cpp reads: llvm::Q; llvm::Take(long)",
            ],
            value: 3,
        },
    ),
];
