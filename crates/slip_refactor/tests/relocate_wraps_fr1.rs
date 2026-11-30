//! WP-194 fix round 1: the review's findings F1-F7 as tests, and the variants of
//! the four bug classes the round names (`docs/wp/WP-194.md`, "Fix round 1"):
//!
//! - (A) one fact decided at two sites (F1: who writes an opening, for M4);
//! - (B) a fact read from one unit's parse instead of the fold (F2: the runs of an
//!   owned-macro block wrapped whole);
//! - (C) a refusal whose pin set does not cure (F3);
//! - (D) bytes the wrap writes that are not the source's bytes (F4, F5).
//!
//! Every variant runs the in-process migration driver until its pins cure it
//! (at most four rounds), then compiles the pre-image and the final post-image
//! with `clang++-19 -std=c++20` in every `-D` view, checking that each stayer is
//! reachable as `legacy::x` and each mover as `acme::x`. Each variant prints one
//! `VARIANT|class|name|view|pre|post|rounds` line (`--nocapture`).

#![allow(clippy::too_many_lines)]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use common::migrate_driver::{CaseResult, run_inline_case};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::edits::{Piece, Reason, Side};
use slip_model::editset::{Cause, SetState};
use slip_model::migrate::MigrateRule;
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase};
use slip_refactor::relocate::{
    EmptyBlocks, NameComponent, WRAP_CLOSE_RANK, WRAP_REOPEN_RANK, WrapPlan, plan_wrap_member,
};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

type Files = &'static [(&'static str, &'static str)];
type Views = &'static [(&'static str, &'static [&'static str])];

/// One check of a variant: the entity's display name as a pin renders it
/// (`legacy::m()`), its name relative to the root (`m`, `v1::m`), whether it is a
/// type, and the `-D` macro without which it is not declared (if any).
#[derive(Clone, Copy)]
struct Chk {
    display: &'static str,
    rel: &'static str,
    ty: bool,
    only_with: Option<&'static str>,
}

const fn f(display: &'static str, rel: &'static str) -> Chk {
    Chk { display, rel, ty: false, only_with: None }
}

const fn f_if(display: &'static str, rel: &'static str, def: &'static str) -> Chk {
    Chk { display, rel, ty: false, only_with: Some(def) }
}

struct Variant {
    class: &'static str,
    name: &'static str,
    policy: &'static str,
    files: Files,
    /// `None`: every `.cpp` with no flags.
    views: Option<Views>,
    /// The headers the check TU includes.
    include: &'static [&'static str],
    checks: &'static [Chk],
    /// Strings every one of which is among the first round's refusals.
    first: &'static [&'static str],
    /// The pre-image is ill-formed (the variant checks only that Slip converges
    /// without writing anything).
    pre_ill_formed: bool,
}

/// `clang++-19 -std=c++20 -fsyntax-only` on a check TU over `files`: `Ok` or the
/// first error line.
fn clang_check(
    tag: &str,
    files: &BTreeMap<String, Vec<u8>>,
    flags: &[&str],
    check: &str,
) -> String {
    let mut pairs: Vec<(String, Vec<u8>)> =
        files.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    pairs.push(("zz_check.cpp".to_owned(), check.as_bytes().to_vec()));
    let refs: Vec<(&str, &[u8])> = pairs.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&common::work_root(), tag, &refs).unwrap();
    let root = tree.root();
    let out = std::process::Command::new("clang++-19")
        .args(["-std=c++20", "-fsyntax-only", "-Wno-everything"])
        .arg(format!("-I{}", root.display()))
        .arg(format!("-I{}/dep", root.display()))
        .args(flags)
        .arg(root.join("zz_check.cpp"))
        .output()
        .expect("clang++-19 must be installed");
    if out.status.success() {
        return "ok".to_owned();
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err.lines().find(|l| l.contains("error:")).unwrap_or("error").to_owned();
    format!("ERR({})", line.split("error: ").nth(1).unwrap_or(&line))
}

/// The check TU for one view: every check whose macro the view defines, each
/// stayer under `legacy` and each mover under `moved_ns`.
fn check_tu(v: &Variant, flags: &[&str], stays: &[&str], moved_ns: &str) -> String {
    let mut s = String::new();
    for h in v.include {
        writeln!(s, "#include \"{h}\"").unwrap();
    }
    s.push_str("inline void zz_check() {\n");
    for c in v.checks {
        if let Some(d) = c.only_with
            && !flags.contains(&format!("-D{d}").as_str())
        {
            continue;
        }
        let ns = if stays.contains(&c.display) { "legacy" } else { moved_ns };
        if c.ty {
            writeln!(s, "  (void)sizeof({ns}::{});", c.rel).unwrap();
        } else {
            writeln!(s, "  (void)&{ns}::{};", c.rel).unwrap();
        }
    }
    s.push_str("}\n");
    s
}

fn pins_of(res: &CaseResult) -> Vec<String> {
    let mut out = Vec::new();
    for r in &res.rendered_refusals {
        if let Some(idx) = r.find(" pin ") {
            for p in r[idx + 5..].split(", ") {
                let p = p.trim();
                if !p.is_empty() && p != "none" {
                    out.push(p.to_owned());
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// `true` iff `res` is accepted, or refused only because nothing is left to
/// move (every refusal `no_edit` or `no_subject`).
fn converged(res: &CaseResult) -> bool {
    let Some(set) = &res.edit_set else { return false };
    res.rendered_refusals.is_empty()
        && (set.state == SetState::Accepted
            || set.refusals.iter().all(|r| matches!(r.cause, Cause::NoEdit | Cause::NoSubject)))
}

fn run(name: &str, policy: &str, files: Files, views: Option<Views>) -> CaseResult {
    run_inline_case(name, rule(), policy, files, &[], "verified", &[], views)
        .unwrap_or_else(|e| panic!("{name}: driver error {e}"))
}

/// Runs `v` until its pins cure it (at most four rounds), asserting that no
/// refusal pins nothing and that the last round is accepted, then compiles the
/// pre-image and the final post-image in every view. Returns every round.
fn run_variant(v: &Variant) -> Vec<CaseResult> {
    let mut policy = v.policy.to_owned();
    let mut rounds: Vec<CaseResult> = Vec::new();
    for round in 0..4 {
        let r = run(&format!("fr1-{}-r{round}", v.name), &policy, v.files, v.views);
        if v.pre_ill_formed {
            // Slip refuses to run on an observer with errors; nothing is written.
            assert!(
                r.fold_error.as_deref().is_some_and(|e| e.contains("has errors")),
                "{}",
                v.name
            );
            let pre: BTreeMap<String, Vec<u8>> =
                v.files.iter().map(|&(k, s)| (k.to_owned(), s.as_bytes().to_vec())).collect();
            assert_eq!(r.actual_post, pre, "{}", v.name);
            eprintln!(
                "VARIANT|{}|{}|(none)|pre=ERR(ill-formed)|post=unchanged|rounds={}",
                v.class,
                v.name,
                r.fold_error.as_deref().unwrap_or("")
            );
            return vec![r];
        }
        assert!(r.fold_error.is_none(), "{}: fold error {:?}", v.name, r.fold_error);
        for refusal in &r.rendered_refusals {
            assert!(
                !refusal.ends_with("pin none"),
                "{} round {round}: a refusal pins nothing: {:?}",
                v.name,
                r.rendered_refusals
            );
        }
        let pins = pins_of(&r);
        let done = r.rendered_refusals.is_empty();
        rounds.push(r);
        if done {
            break;
        }
        for p in pins {
            let line = format!("stay {p}\n");
            if !policy.contains(&line) {
                if !policy.is_empty() && !policy.ends_with('\n') {
                    policy.push('\n');
                }
                policy.push_str(&line);
            }
        }
    }
    for want in v.first {
        assert!(
            rounds[0].rendered_refusals.iter().any(|r| r.starts_with(want)),
            "{}: first round lacks {want:?}: {:?}",
            v.name,
            rounds[0].rendered_refusals
        );
    }
    let last = rounds.last().unwrap();
    assert!(
        converged(last),
        "{}: no convergence in {} rounds: {}",
        v.name,
        rounds.len(),
        rounds
            .iter()
            .map(|r| format!(
                "{:?} {:?}",
                r.edit_set.as_ref().map(|e| e.state),
                r.rendered_refusals
            ))
            .collect::<Vec<_>>()
            .join(" | ")
    );

    // The stayers of the last round: the policy's `stay` lines.
    let stays: Vec<&str> = policy.lines().filter_map(|l| l.strip_prefix("stay ")).collect();
    let pre: BTreeMap<String, Vec<u8>> =
        v.files.iter().map(|&(k, s)| (k.to_owned(), s.as_bytes().to_vec())).collect();
    let views: Vec<&[&str]> = match v.views {
        Some(vs) => {
            let mut out: Vec<&[&str]> = Vec::new();
            for (_, fl) in vs {
                if !out.contains(fl) {
                    out.push(fl);
                }
            }
            out
        }
        None => vec![&[][..]],
    };
    let moved_ns = if last.actual_post == pre { "legacy" } else { "acme" };
    let summary: Vec<String> = rounds
        .iter()
        .map(|r| {
            if r.rendered_refusals.is_empty() {
                "accepted".to_owned()
            } else {
                r.rendered_refusals.iter().cloned().collect::<Vec<_>>().join("; ")
            }
        })
        .collect();
    for (i, fl) in views.iter().enumerate() {
        let tag = format!("fr1-chk-{}-v{i}", v.name);
        let pre_res = clang_check(&format!("{tag}-pre"), &pre, fl, &check_tu(v, fl, &[], "legacy"));
        let all_stays: Vec<&str> = v.checks.iter().map(|c| c.display).collect();
        let post_res = clang_check(
            &format!("{tag}-post"),
            &last.actual_post,
            fl,
            &check_tu(v, fl, if moved_ns == "legacy" { &all_stays } else { &stays }, moved_ns),
        );
        eprintln!(
            "VARIANT|{}|{}|{}|pre={}|post={}|rounds={}",
            v.class,
            v.name,
            if fl.is_empty() { "(none)".to_owned() } else { fl.join(" ") },
            pre_res,
            post_res,
            summary.join(" => ")
        );
        if v.pre_ill_formed {
            assert_eq!(last.actual_post, pre, "{}: an ill-formed pre-image was changed", v.name);
        } else {
            assert_eq!(pre_res, "ok", "{}: pre-image check fails in view {fl:?}", v.name);
            assert_eq!(
                post_res,
                "ok",
                "{}: post-image check fails in view {fl:?}:\n{}",
                v.name,
                last.actual_post.iter().fold(String::new(), |mut acc, (k, b)| {
                    let _ = write!(acc, "--- {k}\n{}", String::from_utf8_lossy(b));
                    acc
                })
            );
        }
    }
    rounds
}

fn post(res: &CaseResult, file: &str) -> String {
    String::from_utf8_lossy(&res.actual_post[file]).into_owned()
}

// ---------------------------------------------------------------------------
// Class A: one fact decided at two sites (F1, ruling 1).

const A_VARIANTS: &[Variant] = &[
    // F1 (`zz_f1`): `inline` written by a read-only macro, the stayer first. The
    // opening is `09` §9.3 row 2: `macro_body`, pinning the mover.
    Variant {
        class: "A",
        name: "a1-ro-inline-macro-stayer-first",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            (
                "a.h",
                "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.h:3:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // `p04b`: the same, the stayer last.
    Variant {
        class: "A",
        name: "a2-ro-inline-macro-stayer-last",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            (
                "a.h",
                "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.h:3:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // `p04c`: `inline` written by an OWNED macro: no M4 (the header is not the
    // file's bytes alone), the full wrap copies `INL namespace legacy {`.
    Variant {
        class: "A",
        name: "a3-owned-inline-macro-stayer-first",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define INL inline\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &[],
        pre_ill_formed: false,
    },
    // A read-only macro writes only the closing brace.
    Variant {
        class: "A",
        name: "a4-ro-macro-closing-brace",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define END_NS }\n"),
            (
                "a.h",
                "#pragma once\n#include <cfg.h>\nnamespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.h:3:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // A nested opening written by a read-only macro inside a renamed root: the wrap
    // through it refuses `macro_body`.
    Variant {
        class: "A",
        name: "a5-ro-inline-macro-nested-opening",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            (
                "a.h",
                "#pragma once\n#include <cfg.h>\nnamespace legacy {\ninline int m0() { return 0; }\nINL namespace v1 {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m"), f("legacy::m0()", "m0")],
        first: &["refuse(macro_body)"],
        pre_ill_formed: false,
    },
    // The read-only `INL` is `inline` under `-DA` and empty otherwise: two views,
    // two writers (macro in one, file in the other).
    Variant {
        class: "A",
        name: "a6-ro-inline-macro-one-view",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "dep/cfg.h",
                "#pragma once\n#ifdef A\n#define INL inline\n#else\n#define INL\n#endif\n",
            ),
            (
                "h.h",
                "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        // The two views open the block at two offsets (`INL` or `namespace`): the
        // fold reads two openings of one block and refuses the root, pinning the
        // mover (`include_split`, its reason for an opening that differs by view).
        first: &["refuse(include_split) h.h:3:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // An owned macro writes the whole opening (`BEGIN_NS`), the stayer first: no M4,
    // the full wrap respells `namespace legacy {`.
    Variant {
        class: "A",
        name: "a7-owned-begin-ns-stayer-first",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int s() { return 0; }\ninline int m() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &[],
        pre_ill_formed: false,
    },
    // A read-only `INL` on a root with no stayer: no header is respelled, so the
    // name (a file token) is renamed (`AllMovers` is not refused).
    Variant {
        class: "A",
        name: "a8-ro-inline-macro-all-movers",
        policy: "",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            (
                "a.h",
                "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m")],
        first: &[],
        pre_ill_formed: false,
    },
    // Ruling 1, the invocation half of the chain: an owned macro invoked from a
    // read-only macro's body. Every token is spelled in an owned file, but the
    // opening is written through a read-only body, so it is not owned: the fold
    // refuses `macro_body` (a wrap could not be written there).
    Variant {
        class: "A",
        name: "a9-owned-macro-invoked-by-read-only-macro",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/ro.h", "#pragma once\n#define RO_OPEN BEGIN_NS\n"),
            (
                "a.h",
                "#pragma once\n#include <ro.h>\n#define BEGIN_NS namespace legacy {\nRO_OPEN\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.h:4:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
];

#[test]
fn class_a_one_writer_predicate_for_m4() {
    for v in A_VARIANTS {
        run_variant(v);
    }
}

/// `p04c` exactly (kills M9 and M9b: M4 at an owned-macro opening, in `plan_wraps`
/// alone or in both sites): an opening whose `inline` an owned macro writes gets
/// the full wrap, both halves copying `INL`.
#[test]
fn p04c_owned_inline_macro_gets_the_full_wrap_exactly() {
    let r = run(
        "fr1-p04c-exact",
        "stay legacy::s()\n",
        &[
            (
                "a.h",
                "#pragma once\n#define INL inline\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    assert_eq!(r.edit_set.as_ref().map(|e| e.state), Some(SetState::Accepted), "{}", r.summary());
    assert_eq!(
        post(&r, "a.h"),
        "#pragma once\n#define INL inline\nINL namespace acme {\n} INL namespace legacy {\ninline int s() { return 0; }\n} INL namespace acme {\ninline int m() { return 0; }\n}\n"
    );
}

// ---------------------------------------------------------------------------
// Class B: a fact read from one unit's parse instead of the fold (F2, ruling 2).

const B_VARIANTS: &[Variant] = &[
    // F2 (`zz_f2`): `MAYBE` is a stayer under `-DA` and empty otherwise.
    Variant {
        class: "B",
        name: "b1-owned-macro-runs-two-views",
        policy: "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
        files: &[
            (
                "h.h",
                "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n#ifdef A\n#define MAYBE inline int s2() { return 2; }\n#else\n#define MAYBE\n#endif\nBEGIN_NS\ninline int s1() { return 1; }\nMAYBE\ninline int s3() { return 3; }\nEND_NS\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[
            f("legacy::s1()", "s1"),
            f_if("legacy::s2()", "s2", "A"),
            f("legacy::s3()", "s3"),
            f("legacy::m()", "m"),
        ],
        first: &[],
        pre_ill_formed: false,
    },
    // Three views; `s2` only in the middle one (`-DB`), `s4` only in the first.
    Variant {
        class: "B",
        name: "b2-owned-macro-runs-three-views-middle-member",
        policy: "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\nstay legacy::s4()\n",
        files: &[
            (
                "h.h",
                "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n#ifdef B\n#define MID inline int s2() { return 2; }\n#else\n#define MID\n#endif\n#ifdef A\n#define FIRST inline int s4() { return 4; }\n#else\n#define FIRST\n#endif\nBEGIN_NS\ninline int s1() { return 1; }\nMID\ninline int s3() { return 3; }\nFIRST\nEND_NS\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
            ("c.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &["-DB"]), ("c.cpp", &[])]),
        include: &["h.h"],
        checks: &[
            f("legacy::s1()", "s1"),
            f_if("legacy::s2()", "s2", "B"),
            f("legacy::s3()", "s3"),
            f_if("legacy::s4()", "s4", "A"),
            f("legacy::m()", "m"),
        ],
        first: &[],
        pre_ill_formed: false,
    },
    // The same in a plain (file-written) mixed block, which the fold always served.
    Variant {
        class: "B",
        name: "b3-mixed-runs-three-views-middle-member",
        policy: "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
        files: &[
            (
                "h.h",
                "#pragma once\n#ifdef B\n#define MID inline int s2() { return 2; }\n#else\n#define MID\n#endif\nnamespace legacy {\ninline int m0() { return 0; }\ninline int s1() { return 1; }\nMID\ninline int s3() { return 3; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
            ("c.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &["-DB"]), ("c.cpp", &[])]),
        include: &["h.h"],
        checks: &[
            f("legacy::s1()", "s1"),
            f_if("legacy::s2()", "s2", "B"),
            f("legacy::s3()", "s3"),
            f("legacy::m0()", "m0"),
            f("legacy::m()", "m"),
        ],
        first: &[],
        pre_ill_formed: false,
    },
    // A macro that expands to a stayer in one view and a mover in the other, in a
    // block of an owned macro.
    Variant {
        class: "B",
        name: "b4-owned-macro-member-stayer-or-mover-by-view",
        policy: "stay legacy::s1()\nstay legacy::s2()\n",
        files: &[
            (
                "h.h",
                "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n#ifdef A\n#define X inline int s2() { return 2; }\n#else\n#define X inline int m2() { return 2; }\n#endif\nBEGIN_NS\ninline int s1() { return 1; }\nX\nEND_NS\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[f("legacy::s1()", "s1"), f_if("legacy::s2()", "s2", "A"), f("legacy::m()", "m")],
        first: &[],
        pre_ill_formed: false,
    },
];

#[test]
fn class_b_runs_come_from_the_fold() {
    for v in B_VARIANTS {
        run_variant(v);
    }
}

/// `zz_f2` exactly: `MAYBE` (a stayer under `-DA`) stays in `legacy` in one run
/// with `s1` and `s3`, which the fold computed over both observers.
#[test]
fn f2_owned_macro_block_wraps_one_run_from_the_fold() {
    let v = &B_VARIANTS[0];
    let r = run("fr1-f2-exact", v.policy, v.files, v.views);
    let p = post(&r, "h.h");
    assert!(!p.contains("} namespace acme {\nMAYBE\n"), "{p}");
    assert!(
        p.contains("BEGIN_NS\n} namespace legacy {\ninline int s1() { return 1; }\nMAYBE\ninline int s3() { return 3; }\n} namespace acme {\nEND_NS\n"),
        "{p}"
    );
}

// ---------------------------------------------------------------------------
// Class C: a refusal whose pin set does not cure (F3, ruling 3).

const C_VARIANTS: &[Variant] = &[
    // F3 (`zz_f3`, `p22`): a block of stayers, mixed only for a skipped group, with
    // a stayer crossing a macro boundary: no mover to pin, so the root is kept whole.
    Variant {
        class: "C",
        name: "c1-no-mover-crossing-stayer",
        policy: "stay legacy::s()\nstay legacy::t()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\ninline int t() { return 0; }\n#ifdef NEVER\ninline int u() { return 0; }\n#endif\nPRE s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::t()", "t")],
        first: &[],
        pre_ill_formed: false,
    },
    // The same with a mover in the root: the crossing stayer pins it, and cures.
    Variant {
        class: "C",
        name: "c2-crossing-stayer-pins-root-mover",
        policy: "stay legacy::in::s()\nstay legacy::in::t()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\ninline int m() { return 0; }\nnamespace in {\ninline int t() { return 0; }\nPRE s() { return 0; }\n}\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[
            f("legacy::in::s()", "in::s"),
            f("legacy::in::t()", "in::t"),
            f("legacy::m()", "m"),
        ],
        first: &["refuse(crossing)"],
        pre_ill_formed: false,
    },
    // `move-conditional-split-refused` (fixture), until it converges.
    Variant {
        class: "C",
        name: "c3-conditional-split-fixture",
        policy: "stay legacy::s()\n",
        files: &[(
            "a.cpp",
            "#define FLAG 1\nnamespace legacy {\nconstexpr int m1() { return 0; }\nconstexpr int s() {\n#if FLAG\n  return 1;\n}\n#else\n  return 2;\n}\n#endif\nconstexpr int m2() { return 3; }\n}\n",
        )],
        views: None,
        include: &["a.cpp"],
        checks: &[f("legacy::s()", "s"), f("legacy::m1()", "m1"), f("legacy::m2()", "m2")],
        first: &["refuse(conditional_split) a.cpp:4:1 pin legacy::m1(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // An owned-macro expansion of stayers no wrap can serve, while another expansion
    // renames: the refusal pins that expansion's mover (from the basis).
    Variant {
        class: "C",
        name: "c4-owned-macro-unwrappable-expansion",
        policy: "stay legacy::s()\n",
        files: &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            ("a.cpp", "#include \"ns.h\"\nBEGIN_NS\nint m() { return 1; }\nEND_NS\n"),
            (
                "b.cpp",
                "#include \"ns.h\"\nBEGIN_NS\n#if 1\nint s() {\n#else\nint other() {\n#endif\n  return 2;\n}\nEND_NS\n",
            ),
        ],
        views: None,
        include: &["a.cpp", "b.cpp"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(conditional_split) b.cpp:4:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // The same where the movers of the renaming expansions are in two other TUs.
    Variant {
        class: "C",
        name: "c5-owned-macro-unwrappable-two-renaming-expansions",
        policy: "stay legacy::s()\n",
        files: &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            ("a.cpp", "#include \"ns.h\"\nBEGIN_NS\nint m() { return 1; }\nEND_NS\n"),
            (
                "c.cpp",
                "#include \"ns.h\"\nBEGIN_NS\nint m3() { return 1; }\nint s3() { return 3; }\nEND_NS\n",
            ),
            (
                "b.cpp",
                "#include \"ns.h\"\nBEGIN_NS\n#if 1\nint s() {\n#else\nint other() {\n#endif\n  return 2;\n}\nEND_NS\n",
            ),
        ],
        views: None,
        include: &["a.cpp", "c.cpp", "b.cpp"],
        checks: &[
            f("legacy::s()", "s"),
            f("legacy::m()", "m"),
            f("legacy::m3()", "m3"),
            f("legacy::s3()", "s3"),
        ],
        first: &["refuse(conditional_split) b.cpp:4:1 pin legacy::m(), legacy::m3()"],
        pre_ill_formed: false,
    },
    // Ruling 3 in the fold: an inexact owned macro with one expansion of movers
    // (it renames) and one of stayers, mixed only for a skipped group (no mover to
    // pin). That root is kept whole, and the basis holds no refusal that pins
    // nothing (the driver checks every basis refusal).
    Variant {
        class: "C",
        name: "c6-inexact-macro-no-mover-expansion",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS namespace __attribute__((visibility(\"default\"))) legacy {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 1; }\nEND_NS\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nBEGIN_NS\ninline int s() { return 2; }\n#ifdef NEVER\ninline int t() { return 3; }\n#endif\nEND_NS\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.h:4:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
];

#[test]
fn class_c_every_refusal_cures() {
    for v in C_VARIANTS {
        run_variant(v);
    }
}

/// `zz_f3` exactly: no refusal pins nothing, and the root keeps its name (M2).
#[test]
fn f3_no_mover_keeps_the_root_whole() {
    let v = &C_VARIANTS[0];
    let r = run("fr1-f3-exact", v.policy, v.files, v.views);
    assert!(r.rendered_refusals.is_empty(), "{:?}", r.rendered_refusals);
    assert_eq!(post(&r, "a.h"), v.files[0].1);
}

// ---------------------------------------------------------------------------
// Class D: bytes the wrap writes that are not the source's bytes (F4, F5,
// rulings 4 and 5).

const D_VARIANTS: &[Variant] = &[
    // F4 (`zz_f4`): an owned macro writes an attribute into the header: `macro_body`.
    Variant {
        class: "D",
        name: "d1-owned-macro-header-attribute",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS namespace __attribute__((visibility(\"hidden\"))) legacy {\n#define END_NS }\nBEGIN_NS\nint m() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(macro_body) a.h:4:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // The attribute after the name (GNU form).
    Variant {
        class: "D",
        name: "d2-owned-macro-header-attribute-after-name",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS namespace legacy __attribute__((visibility(\"hidden\"))) {\n#define END_NS }\nBEGIN_NS\nint m() { return 1; }\nint s() { return 2; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(macro_body)"],
        pre_ill_formed: false,
    },
    // An inexact header in one expansion of the macro, the stayers in another: every
    // renaming expansion refuses (the macro would need respelling where it wraps).
    Variant {
        class: "D",
        name: "d3-owned-macro-inexact-stayers-elsewhere",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "ns.h",
                "#pragma once\n#define BEGIN_NS namespace __attribute__((visibility(\"default\"))) legacy {\n#define END_NS }\n",
            ),
            ("a.cpp", "#include \"ns.h\"\nBEGIN_NS\nint m() { return 1; }\nEND_NS\n"),
            ("b.cpp", "#include \"ns.h\"\nBEGIN_NS\nint s() { return 2; }\nEND_NS\n"),
        ],
        views: None,
        include: &["a.cpp", "b.cpp"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.cpp:2:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // N3: an exact owned header with `inline` keeps it in both halves.
    Variant {
        class: "D",
        name: "d4-owned-macro-inline-header",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS inline namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &[],
        pre_ill_formed: false,
    },
    // F5 (`zz_f5`): a directive inside the copied header range: `directive`.
    Variant {
        class: "D",
        name: "d5-directive-in-header",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define X 1\nnamespace legacy\n#pragma push_macro(\"X\")\n#undef X\n#define X 2\n{\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#pragma pop_macro(\"X\")\nstatic_assert(X == 1);\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive) a.h:3:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // `_Pragma` in the header range: a directive written inline.
    Variant {
        class: "D",
        name: "d6-pragma-operator-in-header",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy _Pragma(\"clang diagnostic push\") {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n_Pragma(\"clang diagnostic pop\")\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive) a.h:2:1"],
        pre_ill_formed: false,
    },
    // A directive only in a nested opening's header.
    Variant {
        class: "D",
        name: "d7-directive-in-nested-header",
        policy: "stay legacy::in::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m0() { return 0; }\nnamespace in\n#define Y 1\n{\ninline int m() { return 0; }\ninline int s() { return Y; }\n}\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[
            f("legacy::in::s()", "in::s"),
            f("legacy::in::m()", "in::m"),
            f("legacy::m0()", "m0"),
        ],
        first: &["refuse(directive) a.h:4:1"],
        pre_ill_formed: false,
    },
    // A `#` in a comment or string of the header is no directive: copied.
    Variant {
        class: "D",
        name: "d8-hash-in-header-comment",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace /* not a # directive */ [[deprecated(\"#x\")]] legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &[],
        pre_ill_formed: false,
    },
    // A comment line of the header that begins with `#`: `slip_kiln`'s interim
    // directive test (`ranges::touches_directive`, WP-084) reads it as a directive
    // line and refuses the name token's site, conservatively and curably.
    Variant {
        class: "D",
        name: "d8b-hash-starting-a-comment-line",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace /* not a\n# directive */ legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive)"],
        pre_ill_formed: false,
    },
    // An owned macro writing a nested-form header `namespace legacy::in {`.
    Variant {
        class: "D",
        name: "d9-owned-macro-nested-form-header",
        policy: "stay legacy::in::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS namespace legacy::in {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::in::s()", "in::s"), f("legacy::in::m()", "in::m")],
        first: &[],
        pre_ill_formed: false,
    },
    // An owned macro writing only the name (`#define NSNAME legacy`): the header is
    // copied, the invocation respelled.
    Variant {
        class: "D",
        name: "d10-owned-name-macro-mixed",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSNAME legacy\nnamespace [[deprecated]] NSNAME {\ninline int m() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &[],
        pre_ill_formed: false,
    },
    // The same macro writing an attribute after the name: `macro_body`.
    Variant {
        class: "D",
        name: "d11-owned-name-macro-with-attribute",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSNAME legacy __attribute__((visibility(\"hidden\")))\nnamespace NSNAME {\ninline int m() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(macro_body)"],
        pre_ill_formed: false,
    },
    // Ruling 4, a header token that is a macro: `SEP` expands to `::`, so the
    // owned macro writes `namespace legacy::v1 {` through a second macro. The
    // header is not exactly `[inline] namespace name {` as the macro spells it
    // (respelling it without `SEP` would write `namespace acme v1 {`): refused.
    Variant {
        class: "D",
        name: "d12-owned-macro-header-through-a-separator-macro",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define SEP ::\n#define BEGIN_NS namespace legacy SEP v1 {\n#define END_NS }\nBEGIN_NS\ninline int s() { return 1; }\ninline int m() { return 2; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
        first: &["refuse(macro_body) a.h:5:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
];

#[test]
fn class_d_wraps_write_only_the_sources_bytes() {
    for v in D_VARIANTS {
        run_variant(v);
    }
}

/// N3 exactly: the respelled owned-macro header keeps `inline` in both halves.
#[test]
fn owned_macro_inline_header_respelled_with_inline() {
    let v = &D_VARIANTS[3];
    let r = run("fr1-n3-exact", v.policy, v.files, v.views);
    assert_eq!(r.edit_set.as_ref().map(|e| e.state), Some(SetState::Accepted), "{}", r.summary());
    let p = post(&r, "a.h");
    assert!(
        p.contains(
            "inline int m() { return 1; }\n} inline namespace legacy {\ninline int s() { return 2; }\n} inline namespace acme {\ninline int m2()"
        ),
        "{p}"
    );
}

/// `zz_f4` exactly: nothing is written, the macro-written attribute survives.
#[test]
fn f4_inexact_owned_macro_header_refuses() {
    let v = &D_VARIANTS[0];
    let r = run("fr1-f4-exact", v.policy, v.files, v.views);
    assert_eq!(r.edit_set.as_ref().map(|e| e.state), Some(SetState::Refused));
    assert!(!post(&r, "a.h").contains("} namespace legacy {"));
    // The refusal's detail names the header the macro writes.
    assert!(
        r.claim_notes.iter().any(|n| n.contains("is not exactly `[inline] namespace name {`")),
        "{:?}",
        r.claim_notes
    );
}

/// `zz_f5` exactly: the directive is not repeated.
#[test]
fn f5_directive_in_header_refuses() {
    let v = &D_VARIANTS[4];
    let r = run("fr1-f5-exact", v.policy, v.files, v.views);
    assert_eq!(post(&r, "a.h").matches("#pragma push_macro").count(), 1);
    assert_eq!(r.edit_set.as_ref().map(|e| e.state), Some(SetState::Refused));
}

// ---------------------------------------------------------------------------
// F6 (ruling 6): an inline namespace some of whose openings move while others stay.

const F6_VARIANTS: &[Variant] = &[
    // `zz_f6`: the `inline` opening is owned and stays, the plain one moves.
    Variant {
        class: "F6",
        name: "f6a-inline-owned-stays",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) b.h:3:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // The `inline` opening in a read-only file.
    Variant {
        class: "F6",
        name: "f6b-inline-readonly",
        policy: "",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int d() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include <a.h>\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) b.h:3:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // The `inline` opening in a dependency the migration owns none of (another
    // root directory, read-only).
    Variant {
        class: "F6",
        name: "f6c-inline-in-dependency-tree",
        policy: "",
        files: &[
            (
                "dep/lib/v.h",
                "#pragma once\nnamespace legacy { inline namespace v1 { struct D {}; } }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include <lib/v.h>\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening)"],
        pre_ill_formed: false,
    },
    // Nested two levels deep: `legacy::a::v1`.
    Variant {
        class: "F6",
        name: "f6d-nested-two-levels",
        policy: "stay legacy::a::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { namespace a { inline namespace v1 {\ninline int s() { return 1; }\n} } }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace a { namespace v1 {\ninline int m() { return 2; }\n} } }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::a::v1::s()", "a::s"), f("legacy::a::v1::m()", "a::m")],
        first: &["refuse(inline_reopening)"],
        pre_ill_formed: false,
    },
    // The `inline` opening moves and the plain one stays (the reversed shape).
    Variant {
        class: "F6",
        name: "f6e-inline-moves-plain-stays",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int s() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) a.h:2:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // The `inline` opening after the plain one: ill-formed C++ before Slip runs.
    Variant {
        class: "F6",
        name: "f6f-inline-after-plain",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { inline namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &[],
        pre_ill_formed: true,
    },
    // `inline` only in one `-D` view.
    Variant {
        class: "F6",
        name: "f6g-inline-in-one-view",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#ifdef A\n#define INL inline\n#else\n#define INL\n#endif\nnamespace legacy { INL namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
        first: &["refuse(inline_reopening)"],
        pre_ill_formed: false,
    },
];

#[test]
fn f6_inline_namespace_split_refuses_and_cures() {
    for v in F6_VARIANTS {
        run_variant(v);
    }
}

// ---------------------------------------------------------------------------
// Small findings: the shared offset after an `#include` (09 §5.4), p08 / p08b.

#[test]
fn include_trailing_half_and_next_leading_half_share_an_offset() {
    // `p08`: the trailing half after the read-only include and the next stayer's
    // leading half... here the include is a stayer run and the mover follows.
    let r = run(
        "fr1-p08",
        "stay legacy::s()\n",
        &[
            ("dep/ro.def", "inline int d1() { return 1; }\n"),
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#include <ro.def>\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    assert_eq!(r.edit_set.as_ref().map(|e| e.state), Some(SetState::Accepted), "{}", r.summary());
    // `after` the include's last token, then `before` the stayer, at one offset:
    // apply writes the `after` half first (`spec/edits.md` §4.2).
    assert_eq!(
        post(&r, "a.h"),
        "#pragma once\nnamespace acme {\ninline int m() { return 0; }\n} namespace legacy {\n#include <ro.def>\n} namespace acme {\n} namespace legacy {\ninline int s() { return 0; }\n} namespace acme {\ninline int m2() { return 0; }\n}\n"
    );
    let chk = "#include \"a.h\"\ninline void zz() { (void)&legacy::d1; (void)&legacy::s; (void)&acme::m; (void)&acme::m2; }\n";
    assert_eq!(clang_check("fr1-p08-chk", &r.actual_post, &[], chk), "ok");

    // `p08b`: two includes, each its own run (`09` §5.3: an include ends a run).
    let r = run(
        "fr1-p08b",
        "",
        &[
            ("dep/ro1.def", "inline int d1() { return 1; }\n"),
            ("dep/ro2.def", "inline int d2() { return 2; }\n"),
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#include <ro1.def>\n#include <ro2.def>\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    assert_eq!(r.edit_set.as_ref().map(|e| e.state), Some(SetState::Accepted), "{}", r.summary());
    assert_eq!(
        post(&r, "a.h"),
        "#pragma once\nnamespace acme {\ninline int m() { return 0; }\n} namespace legacy {\n#include <ro1.def>\n} namespace acme {\n} namespace legacy {\n#include <ro2.def>\n} namespace acme {\ninline int m2() { return 0; }\n}\n"
    );
    let chk = "#include \"a.h\"\ninline void zz() { (void)&legacy::d1; (void)&legacy::d2; (void)&acme::m; (void)&acme::m2; }\n";
    assert_eq!(clang_check("fr1-p08b-chk", &r.actual_post, &[], chk), "ok");
}

// ---------------------------------------------------------------------------
// F7: the routine (`08` §4.9, as amended by this round).

fn nm(n: &[u8]) -> Vec<NameComponent> {
    vec![NameComponent { text: n.to_vec(), key: None }]
}

fn own_of(tree: &Tree) -> Ownership {
    let root = tree.root().to_string_lossy().into_owned();
    Ownership {
        owned: vec![root.as_bytes().to_vec()],
        readonly: vec![format!("{root}/dep").into_bytes()],
        rebuilt: Vec::new(),
    }
}

/// Calls `plan_wrap_member` on `member` (a display name) under the root
/// `legacy` of `main`, with `outer` and `empty_blocks`.
fn routine(
    tag: &str,
    files: &[(&str, &str)],
    main: &str,
    member: &str,
    outer: &[NameComponent],
    empty_blocks: EmptyBlocks,
) -> (WrapPlan, String) {
    let pairs: Vec<(&str, &[u8])> = files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), tag, &pairs).unwrap();
    let dep = format!("-I{}/dep", tree.root().display());
    let obs = tree.observer(main, "c++20", &[dep.as_str()]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let own = own_of(&tree);
    let (_, res) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
        let ast = unit.ast();
        let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
        let root_ns = ast
            .decls
            .ids()
            .find(|&d| {
                ast.decls.get(d).kind() == DeclKind::Namespace
                    && slip_digest::display_name(ast, d) == "legacy"
            })
            .unwrap();
        let target = ast
            .decls
            .ids()
            .find(|&d| {
                let n = slip_digest::display_name(ast, d);
                // Members of an inline namespace display without it.
                n == member || Some(n.as_str()) == member.strip_prefix("legacy::")
            })
            .unwrap_or_else(|| panic!("{tag}: no {member}"));
        let plan = plan_wrap_member(
            unit,
            target,
            root_ns,
            &own,
            &sp,
            outer,
            &nm(b"legacy"),
            vec![Digest([0xAA; 32])],
            empty_blocks,
        )?;
        // Render the halves with each `Piece::Copy` read from the main file.
        let text = std::fs::read_to_string(tree.root().join(main)).unwrap();
        let render = |pieces: &[Piece]| -> String {
            pieces
                .iter()
                .map(|p| match p {
                    Piece::Literal(b) => String::from_utf8_lossy(b).into_owned(),
                    Piece::Identifier { text, .. } => String::from_utf8_lossy(text).into_owned(),
                    Piece::Copy(pl) => text[pl.lo as usize..pl.hi as usize].to_owned(),
                    _ => String::new(),
                })
                .collect()
        };
        let shown = match &plan {
            WrapPlan::Wrap { leading, trailing, .. } => format!(
                "lead={:?} trail={:?}",
                leading.as_ref().map(|h| (h.at, render(&h.pieces))),
                trailing.as_ref().map(|h| (h.at, render(&h.pieces)))
            ),
            WrapPlan::Refuse { reason, .. } => format!("refuse {reason:?}"),
        };
        Ok::<_, String>((plan, shown))
    })
    .unwrap();
    res.unwrap().unwrap()
}

#[test]
fn routine_rule4_read_only_macro_refuses_owned_exact_wraps_inexact_refuses() {
    let body = "BEGIN_NS\nint m1() { return 1; }\nint stayer() { return 2; }\nint m2() { return 3; }\nEND_NS\n";
    // A read-only definition (`_LIBCPP_BEGIN_NAMESPACE_STD`-like): `macro_body`.
    let (plan, shown) = routine(
        "fr1-routine-ro",
        &[
            ("dep/ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            ("a.cpp", &format!("#include <ns.h>\n{body}")),
        ],
        "a.cpp",
        "legacy::stayer()",
        &nm(b"acme"),
        EmptyBlocks::Avoid,
    );
    assert!(matches!(plan, WrapPlan::Refuse { reason: Reason::MacroBody, .. }), "{shown}");

    // An owned definition with the exact header: the header is respelled.
    let (plan, shown) = routine(
        "fr1-routine-owned-exact",
        &[(
            "a.cpp",
            &format!("#define BEGIN_NS inline namespace legacy {{\n#define END_NS }}\n{body}"),
        )],
        "a.cpp",
        "legacy::stayer()",
        &nm(b"acme"),
        EmptyBlocks::Avoid,
    );
    match &plan {
        WrapPlan::Wrap { leading: Some(l), trailing: Some(t), .. } => {
            assert_eq!(l.side, Side::Before);
            assert_eq!(l.rank, WRAP_REOPEN_RANK);
            assert_eq!(t.side, Side::After);
            assert_eq!(t.rank, WRAP_CLOSE_RANK);
        }
        other => panic!("expected both halves, got {other:?}"),
    }
    assert!(shown.contains("\"} inline namespace legacy {\""), "{shown}");
    assert!(shown.contains("\"} inline namespace acme {\""), "{shown}");

    // An owned definition with an attribute in the header: `macro_body`.
    let (plan, shown) = routine(
        "fr1-routine-owned-inexact",
        &[(
            "a.cpp",
            &format!(
                "#define BEGIN_NS namespace [[deprecated]] legacy {{\n#define END_NS }}\n{body}"
            ),
        )],
        "a.cpp",
        "legacy::stayer()",
        &nm(b"acme"),
        EmptyBlocks::Avoid,
    );
    assert!(matches!(plan, WrapPlan::Refuse { reason: Reason::MacroBody, .. }), "{shown}");

    // An opening in a read-only file: `not_owned`.
    let (plan, shown) = routine(
        "fr1-routine-not-owned",
        &[
            ("dep/ro.h", "#pragma once\nnamespace legacy {\nint m1();\nint stayer();\n}\n"),
            ("a.cpp", "#include <ro.h>\n"),
        ],
        "a.cpp",
        "legacy::stayer()",
        &nm(b"acme"),
        EmptyBlocks::Avoid,
    );
    assert!(matches!(plan, WrapPlan::Refuse { reason: Reason::NotOwned, .. }), "{shown}");
}

#[test]
fn routine_rule1_avoids_empty_blocks_at_any_depth() {
    let src = "namespace legacy {\nint m0();\nnamespace in {\nint s();\nint m();\n}\n}\n";
    // `s` first in `in`, which is not first in `legacy`: the leading half moves
    // before `namespace in {`, closing and reopening one level.
    let (plan, shown) = routine(
        "fr1-routine-avoid-1",
        &[("a.cpp", src)],
        "a.cpp",
        "legacy::in::s()",
        &nm(b"acme"),
        EmptyBlocks::Avoid,
    );
    let at_in = src.find("namespace in").unwrap() as u64;
    assert!(
        shown.contains(&format!("lead=Some(({at_in}, \"}} namespace legacy {{\"))")),
        "{shown}"
    );
    assert!(shown.contains("\"} } namespace acme { namespace in {\""), "{shown}");
    assert!(matches!(plan, WrapPlan::Wrap { m4_keeps_root_header: false, .. }));

    // The same run in `RootOnly` (the migration's mode): the full wrap.
    let (_, shown) = routine(
        "fr1-routine-rootonly-1",
        &[("a.cpp", src)],
        "a.cpp",
        "legacy::in::s()",
        &nm(b"acme"),
        EmptyBlocks::RootOnly,
    );
    assert!(shown.contains("\"} } namespace legacy { namespace in {\""), "{shown}");

    // `s` first in `in`, first in `legacy`: the leading half is omitted, and the
    // root keeps its header.
    let src2 = "namespace legacy {\nnamespace in {\nint s();\nint m();\n}\nint m0();\n}\n";
    let (plan, shown) = routine(
        "fr1-routine-avoid-2",
        &[("a.cpp", src2)],
        "a.cpp",
        "legacy::in::s()",
        &nm(b"acme"),
        EmptyBlocks::Avoid,
    );
    assert!(shown.starts_with("lead=None"), "{shown}");
    assert!(matches!(plan, WrapPlan::Wrap { m4_keeps_root_header: true, .. }), "{shown}");

    // `s` last in `in`, `in` last in `legacy`: the trailing half is omitted.
    let src3 = "namespace legacy {\nint m0();\nnamespace in {\nint m();\nint s();\n}\n}\n";
    let (_, shown) = routine(
        "fr1-routine-avoid-3",
        &[("a.cpp", src3)],
        "a.cpp",
        "legacy::in::s()",
        &nm(b"acme"),
        EmptyBlocks::Avoid,
    );
    assert!(shown.ends_with("trail=None"), "{shown}");

    // `s` first in `in`, whose opening an owned macro writes: that level keeps its
    // half (only file-written openings are moved past), so the leading half is at
    // `s`, closing and reopening both levels.
    let src4 = "#define BEGIN_IN namespace in {\nnamespace legacy {\nint m0();\nBEGIN_IN\nint s();\nint m();\n}\n}\n";
    let (_, shown) = routine(
        "fr1-routine-avoid-4",
        &[("a.cpp", src4)],
        "a.cpp",
        "legacy::in::s()",
        &nm(b"acme"),
        EmptyBlocks::Avoid,
    );
    let at_s = src4.find("int s()").unwrap() as u64;
    assert!(shown.starts_with(&format!("lead=Some(({at_s}, ")), "{shown}");

    // The same with a file brace: `INL namespace in {`, an owned `INL`. The level
    // is written by a macro (ruling 1's one predicate), so it keeps its half too,
    // copied with `INL`.
    let src5 = "#define INL inline\nnamespace legacy {\nint m0();\nINL namespace in {\nint s();\nint m();\n}\n}\n";
    let (_, shown) = routine(
        "fr1-routine-avoid-5",
        &[("a.cpp", src5)],
        "a.cpp",
        "legacy::s()",
        &nm(b"acme"),
        EmptyBlocks::Avoid,
    );
    let at_s = src5.find("int s()").unwrap() as u64;
    assert!(shown.starts_with(&format!("lead=Some(({at_s}, ")), "{shown}");
    assert!(shown.contains("INL namespace in {"), "{shown}");
}

#[test]
fn routine_rule2_names_carry_their_keys() {
    let key = Digest([0x5A; 32]);
    let (plan, _) = routine(
        "fr1-routine-keys",
        &[("a.cpp", "namespace legacy {\nint m1();\nint s();\nint m2();\n}\n")],
        "a.cpp",
        "legacy::s()",
        &[NameComponent { text: b"acme".to_vec(), key: Some(key) }],
        EmptyBlocks::Avoid,
    );
    let WrapPlan::Wrap { trailing: Some(t), leading: Some(l), .. } = plan else {
        panic!("expected both halves");
    };
    assert!(
        t.pieces.iter().any(
            |p| matches!(p, Piece::Identifier { text, key: Some(k) } if text == b"acme" && *k == key)
        ),
        "{:?}",
        t.pieces
    );
    assert!(
        l.pieces
            .iter()
            .any(|p| matches!(p, Piece::Identifier { text, key: None } if text == b"legacy")),
        "{:?}",
        l.pieces
    );
}
