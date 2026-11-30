//! Re-check b of WP-194 fix round 1: independent probes. Not part of the gate.
//!
//! Each probe runs the in-process migration driver through its cure loop (pins
//! made `stay`, at most four rounds), then compiles the pre-image and the final
//! post-image with `clang++-19 -std=c++20` in every `-D` view: every stayer named
//! under `legacy`, every mover under `acme`, plus the probe's own extra lines
//! (`static_assert`s that must hold in both images). Probes never panic on a
//! wrong answer; they print a `PROBE|...` line and the test asserts at the end.

#![allow(clippy::too_many_lines, dead_code)]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use common::migrate_driver::{CaseResult, run_inline_case};
use slip_kiln::tree::Tree;
use slip_model::editset::{Cause, SetState};
use slip_model::migrate::MigrateRule;

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

/// (display as pins render it, name relative to `legacy`/`acme`, `-D` needed)
type Chk = (&'static str, &'static str, Option<&'static str>);

struct P {
    name: &'static str,
    policy: &'static str,
    files: Vec<(&'static str, &'static str)>,
    views: Option<Vec<(&'static str, Vec<&'static str>)>>,
    include: Vec<&'static str>,
    checks: Vec<Chk>,
    /// Extra lines appended to the check TU (both images), at namespace scope.
    extra: &'static str,
}

fn clang(tag: &str, files: &BTreeMap<String, Vec<u8>>, flags: &[&str], check: &str) -> String {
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
        .expect("clang++-19");
    if out.status.success() {
        return "ok".to_owned();
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err.lines().find(|l| l.contains("error:")).unwrap_or("error").to_owned();
    format!("ERR({})", line.split("error: ").nth(1).unwrap_or(&line))
}

fn check_tu(p: &P, flags: &[&str], stays: &[&str], moved: &str) -> String {
    let mut s = String::new();
    for h in &p.include {
        writeln!(s, "#include \"{h}\"").unwrap();
    }
    s.push_str("inline void zz_check() {\n");
    for (disp, rel, only) in &p.checks {
        if let Some(d) = only
            && !flags.contains(&format!("-D{d}").as_str())
        {
            continue;
        }
        let ns = if stays.contains(disp) { "legacy" } else { moved };
        writeln!(s, "  (void)&{ns}::{rel};").unwrap();
    }
    s.push_str("}\n");
    s.push_str(p.extra);
    s
}

fn pins_of(res: &CaseResult) -> Vec<String> {
    let mut out = Vec::new();
    for r in &res.rendered_refusals {
        if let Some(idx) = r.find(" pin ") {
            for q in r[idx + 5..].split(", ") {
                let q = q.trim();
                if !q.is_empty() && q != "none" {
                    out.push(q.to_owned());
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn converged(res: &CaseResult) -> bool {
    let Some(set) = &res.edit_set else { return false };
    res.rendered_refusals.is_empty()
        && (set.state == SetState::Accepted
            || set.refusals.iter().all(|r| matches!(r.cause, Cause::NoEdit | Cause::NoSubject)))
}

fn dump_post(r: &CaseResult) -> String {
    r.actual_post.iter().fold(String::new(), |mut acc, (k, b)| {
        let _ = write!(acc, "--- {k}\n{}", String::from_utf8_lossy(b));
        acc
    })
}

/// Runs `p`; returns `Err(reason)` on a wrong answer or non-convergence.
fn probe(p: &P) -> Result<String, String> {
    let views_ref: Option<Vec<(&str, &[&str])>> =
        p.views.as_ref().map(|v| v.iter().map(|(a, b)| (*a, b.as_slice())).collect());
    let mut policy = p.policy.to_owned();
    let mut rounds: Vec<CaseResult> = Vec::new();
    for round in 0..4 {
        let r = run_inline_case(
            &format!("zz194b-{}-r{round}", p.name),
            rule(),
            &policy,
            &p.files,
            &[],
            "verified",
            &[],
            views_ref.as_deref(),
        )
        .map_err(|e| format!("driver error {e}"))?;
        if let Some(e) = &r.fold_error {
            eprintln!("PROBE|{}|fold_error|{e}", p.name);
            return Err(format!("fold error: {e}"));
        }
        let pins = pins_of(&r);
        let done = r.rendered_refusals.is_empty();
        let none = r.rendered_refusals.iter().any(|s| s.ends_with("pin none"));
        rounds.push(r);
        if done {
            break;
        }
        if none || pins.is_empty() {
            break;
        }
        for q in pins {
            let line = format!("stay {q}\n");
            if !policy.contains(&line) {
                policy.push_str(&line);
            }
        }
    }
    let summary: Vec<String> = rounds
        .iter()
        .map(|r| {
            if r.rendered_refusals.is_empty() {
                format!("{:?}", r.edit_set.as_ref().map(|e| e.state))
            } else {
                r.rendered_refusals.iter().cloned().collect::<Vec<_>>().join("; ")
            }
        })
        .collect();
    let summary = summary.join(" => ");
    let last = rounds.last().unwrap();
    eprintln!("POST {}:\n{}", p.name, dump_post(last));
    if !converged(last) {
        eprintln!("PROBE|{}|NOCONV|{summary}", p.name);
        return Err(format!("no convergence: {summary}"));
    }
    let stays: Vec<&str> = policy.lines().filter_map(|l| l.strip_prefix("stay ")).collect();
    let pre: BTreeMap<String, Vec<u8>> =
        p.files.iter().map(|&(k, s)| (k.to_owned(), s.as_bytes().to_vec())).collect();
    let views: Vec<Vec<&str>> = match &p.views {
        Some(vs) => {
            let mut out: Vec<Vec<&str>> = Vec::new();
            for (_, fl) in vs {
                if !out.contains(fl) {
                    out.push(fl.clone());
                }
            }
            out
        }
        None => vec![vec![]],
    };
    let moved = if last.actual_post == pre { "legacy" } else { "acme" };
    let all: Vec<&str> = p.checks.iter().map(|c| c.0).collect();
    let mut bad = Vec::new();
    for (i, fl) in views.iter().enumerate() {
        let tag = format!("zz194b-chk-{}-v{i}", p.name);
        let a = clang(&format!("{tag}-pre"), &pre, fl, &check_tu(p, fl, &[], "legacy"));
        let b = clang(
            &format!("{tag}-post"),
            &last.actual_post,
            fl,
            &check_tu(p, fl, if moved == "legacy" { &all } else { &stays }, moved),
        );
        eprintln!(
            "PROBE|{}|{}|pre={a}|post={b}|{summary}",
            p.name,
            if fl.is_empty() { "(none)".to_owned() } else { fl.join(" ") }
        );
        if a != "ok" {
            bad.push(format!("pre {fl:?}: {a}"));
        }
        if b != "ok" {
            bad.push(format!("post {fl:?}: {b}"));
        }
    }
    if bad.is_empty() { Ok(summary) } else { Err(format!("{}: {}", bad.join("; "), summary)) }
}

fn run_all(ps: &[P]) {
    let mut fails = Vec::new();
    for p in ps {
        match probe(p) {
            Ok(s) => eprintln!("OK {}: {s}", p.name),
            Err(e) => {
                eprintln!("FAIL {}: {e}", p.name);
                fails.push(format!("{}: {e}", p.name));
            }
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

fn one(files: Vec<(&'static str, &'static str)>) -> Vec<(&'static str, &'static str)> {
    files
}

const S: &str = "inline int s() { return 0; }\n";

// ---------------------------------------------------------------------------
// Q2: the writer predicate on hard shapes.

#[test]
fn zz_q2_writer() {
    let ps = vec![
        // Reverse of a9: an OWNED macro whose body invokes a READ-ONLY macro for
        // `inline`; one expansion renames (all movers), one stays (all stayers).
        P {
            name: "q2a-owned-begin-uses-ro-inline-two-blocks",
            policy: "stay legacy::s()\n",
            files: one(vec![
                ("dep/cfg.h", "#pragma once\n#define RO_INL inline\n"),
                (
                    "a.h",
                    "#pragma once\n#include <cfg.h>\n#define BEGIN_NS RO_INL namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\nBEGIN_NS\ninline int s() { return 0; }\nEND_NS\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)],
            extra: "",
        },
        // Same, the read-only macro writes `namespace`.
        P {
            name: "q2a2-owned-begin-uses-ro-namespace-kw",
            policy: "stay legacy::s()\n",
            files: one(vec![
                ("dep/cfg.h", "#pragma once\n#define RO_NS namespace\n"),
                (
                    "a.h",
                    "#pragma once\n#include <cfg.h>\n#define BEGIN_NS RO_NS legacy {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\nBEGIN_NS\ninline int s() { return 0; }\nEND_NS\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)],
            extra: "",
        },
        // Same as q2a, one mixed block.
        P {
            name: "q2a3-owned-begin-uses-ro-inline-mixed",
            policy: "stay legacy::s()\n",
            files: one(vec![
                ("dep/cfg.h", "#pragma once\n#define RO_INL inline\n"),
                (
                    "a.h",
                    "#pragma once\n#include <cfg.h>\n#define BEGIN_NS RO_INL namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\nEND_NS\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
            ],
            extra: "",
        },
        // A read-only macro body invokes an owned one (a9's shape) with two blocks.
        P {
            name: "q2b-ro-begin-uses-owned-begin-two-blocks",
            policy: "stay legacy::s()\n",
            files: one(vec![
                ("dep/cfg.h", "#pragma once\n#define RO_BEGIN OWN_BEGIN\n"),
                (
                    "a.h",
                    "#pragma once\n#define OWN_BEGIN namespace legacy {\n#include <cfg.h>\nOWN_BEGIN\ninline int m() { return 0; }\n}\nRO_BEGIN\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)],
            extra: "",
        },
        // q2b reversed: the movers come through the read-only macro, the stayers
        // through the owned one directly.
        P {
            name: "q2b2-ro-begin-movers-owned-begin-stayers",
            policy: "stay legacy::s()\n",
            files: one(vec![
                ("dep/cfg.h", "#pragma once\n#define RO_BEGIN OWN_BEGIN\n"),
                (
                    "a.h",
                    "#pragma once\n#define OWN_BEGIN namespace legacy {\n#include <cfg.h>\nRO_BEGIN\ninline int m() { return 0; }\n}\nOWN_BEGIN\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)],
            extra: "",
        },
        // q2b with a mixed block through the read-only path.
        P {
            name: "q2b3-ro-begin-uses-owned-begin-mixed-and-movers",
            policy: "stay legacy::s()\n",
            files: one(vec![
                ("dep/cfg.h", "#pragma once\n#define RO_BEGIN OWN_BEGIN\n"),
                (
                    "a.h",
                    "#pragma once\n#define OWN_BEGIN namespace legacy {\n#include <cfg.h>\nOWN_BEGIN\ninline int m() { return 0; }\n}\nRO_BEGIN\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None), ("legacy::m2()", "m2", None)],
            extra: "",
        },
        // Nested owned macros: NS writes `namespace`, BEGIN_NS writes the rest.
        P {
            name: "q2c-nested-owned-macros",
            policy: "stay legacy::s()\nstay legacy::s2()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define NS namespace\n#define BEGIN_NS NS legacy {\n#define END_NS }\nBEGIN_NS\ninline int s() { return 0; }\ninline int m() { return 0; }\nEND_NS\nBEGIN_NS\ninline int s2() { return 0; }\nEND_NS\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::s2()", "s2", None),
                ("legacy::m()", "m", None),
            ],
            extra: "",
        },
        // Token pasting forms `namespace`.
        P {
            name: "q2d-paste-forms-namespace",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define CAT(a, b) a##b\n#define BEGIN_NS CAT(name, space) legacy {\nBEGIN_NS\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\nBEGIN_NS\ninline int s2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)],
            extra: "",
        },
        // Token pasting forms the name, in a file-written header.
        P {
            name: "q2e-paste-forms-name",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define CAT(a, b) a##b\nnamespace CAT(leg, acy) {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)],
            extra: "",
        },
        // __VA_ARGS__ writes the name.
        P {
            name: "q2f-va-args-name",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define BEGIN_NS(...) namespace __VA_ARGS__ {\nBEGIN_NS(legacy)\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\nBEGIN_NS(legacy)\ninline int s2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)],
            extra: "",
        },
        // __VA_OPT__ writes `inline`.
        P {
            name: "q2g-va-opt-inline",
            policy: "stay legacy::s()\nstay legacy::s2()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define BEGIN_NS(...) __VA_OPT__(inline) namespace legacy {\nBEGIN_NS(x)\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\nBEGIN_NS(x)\ninline int s2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::s2()", "s2", None),
                ("legacy::m()", "m", None),
            ],
            extra: "",
        },
        // Object-like macro expanding to a function-like macro's name.
        P {
            name: "q2h-object-to-function-like",
            policy: "stay legacy::s()\nstay legacy::s2()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define BEGIN_IMPL(n) namespace n {\n#define BEGIN BEGIN_IMPL\n#define LEG legacy\nBEGIN(LEG)\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\nBEGIN(LEG)\ninline int s2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::s2()", "s2", None),
                ("legacy::m()", "m", None),
            ],
            extra: "",
        },
        // An OWNED `INL` that is `inline` in one view and empty in the other.
        P {
            name: "q2i-owned-inl-one-view",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "h.h",
                    "#pragma once\n#ifdef A\n#define INL inline\n#else\n#define INL\n#endif\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ]),
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["h.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)],
            extra: "",
        },
        // BEGIN_NS owned in one view, built on a read-only macro in the other.
        P {
            name: "q2j-begin-owned-or-ro-by-view",
            policy: "stay legacy::s()\n",
            files: one(vec![
                ("dep/cfg.h", "#pragma once\n#define RO_INL inline\n"),
                (
                    "h.h",
                    "#pragma once\n#include <cfg.h>\n#ifdef A\n#define BEGIN_NS namespace legacy {\n#else\n#define BEGIN_NS RO_INL namespace legacy {\n#endif\nBEGIN_NS\ninline int m() { return 0; }\n}\nBEGIN_NS\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ]),
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["h.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)],
            extra: "",
        },
        // `#define SEP ::` in a file-written nested form, no `inline`.
        P {
            name: "q2k-sep-file-nested-form",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define SEP ::\nnamespace legacy SEP v1 {\ninline int s() { return 1; }\ninline int m() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::v1::s()", "v1::s", None), ("legacy::v1::m()", "v1::m", None)],
            extra: "",
        },
        // `namespace a SEP inline b`, file-written.
        P {
            name: "q2l-sep-inline-file-nested-form",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define SEP ::\nnamespace legacy SEP inline v1 {\ninline int s() { return 1; }\ninline int m() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::v1::s()", "v1::s", None), ("legacy::v1::m()", "v1::m", None)],
            extra: "",
        },
        // A read-only `inline` in the C++20 nested form.
        P {
            name: "q2m-ro-inline-in-nested-form",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
                (
                    "a.h",
                    "#pragma once\n#include <cfg.h>\nnamespace legacy::INL v1 {\ninline int s() { return 1; }\ninline int m() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::v1::s()", "v1::s", None), ("legacy::v1::m()", "v1::m", None)],
            extra: "",
        },
        // The plain C++17 nested form at the root, stayer first and last.
        P {
            name: "q2n-root-nested-form-stayer-first",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::v1 {\ninline int s() { return 1; }\ninline int m() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::v1::s()", "v1::s", None), ("legacy::v1::m()", "v1::m", None)],
            extra: "",
        },
        P {
            name: "q2o-root-nested-form-stayer-last",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 2; }\ninline int s() { return 1; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::v1::s()", "v1::s", None), ("legacy::v1::m()", "v1::m", None)],
            extra: "",
        },
        // A macro-written `inline` (read-only) on the nested component, the
        // `SEP` form, inside an owned BEGIN_NS (d12 with a read-only piece).
        P {
            name: "q2p-owned-begin-sep-ro-inline",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                ("dep/cfg.h", "#pragma once\n#define RO_INL inline\n"),
                (
                    "a.h",
                    "#pragma once\n#include <cfg.h>\n#define SEP ::\n#define BEGIN_NS namespace legacy SEP RO_INL v1 {\nBEGIN_NS\ninline int s() { return 1; }\ninline int m() { return 2; }\n}\nBEGIN_NS\ninline int s2() { return 1; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![("legacy::v1::s()", "v1::s", None), ("legacy::v1::m()", "v1::m", None)],
            extra: "",
        },
    ];
    run_all(&ps);
}

// ---------------------------------------------------------------------------
// Q3: cure loops, M2 and divergence.

#[test]
fn zz_q3_cures() {
    let ps = vec![
        // The crossing stayer exists only in view B, a mover only in view A: A
        // renames and wraps, B has no mover (keeps whole).
        P {
            name: "q3a-keep-whole-in-one-view-rename-in-other",
            policy: "stay legacy::s()\nstay legacy::t()\n",
            files: one(vec![
                (
                    "h.h",
                    "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\ninline int t() { return 0; }\n#ifdef A\ninline int m() { return 0; }\n#else\nPRE s() { return 0; }\n#endif\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ]),
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["h.h"],
            checks: vec![
                ("legacy::t()", "t", None),
                ("legacy::m()", "m", Some("A")),
            ],
            // The crossing stayer `s` exists only without `-DA`.
            extra: "#ifndef A\ninline void zz_s() { (void)&legacy::s; }\n#endif\n",
        },
        // Same with a conditional_split stayer run in view B only.
        P {
            name: "q3b-keep-whole-conditional-split-one-view",
            policy: "stay legacy::s()\nstay legacy::t()\n",
            files: one(vec![
                (
                    "h.h",
                    "#pragma once\nnamespace legacy {\n#ifdef A\ninline int m() { return 0; }\n#else\ninline int t() { return 0; }\n#endif\n#define PRE static_assert(true); inline int\n#ifndef A\nPRE s() { return 0; }\n#endif\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ]),
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["h.h"],
            checks: vec![("legacy::m()", "m", Some("A"))],
            extra: "",
        },
        // F6 deviation: an inline namespace with three openings, one inline that
        // stays, two plain that move; plus a sibling namespace that is not inline.
        P {
            name: "q3c-f6-three-openings",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\nnamespace legacy { inline int other() { return 3; } }\n"),
                ("c.h", "#pragma once\n#include \"b.h\"\nnamespace legacy { namespace v1 {\ninline int m3() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"c.h\"\n"),
            ]),
            views: None,
            include: vec!["c.h"],
            checks: vec![
                ("legacy::v1::s()", "s", None),
                ("legacy::v1::m()", "m", None),
                ("legacy::v1::m3()", "m3", None),
                ("legacy::other()", "other", None),
            ],
            extra: "",
        },
        // F6 over-pinning: the inline opening is mixed (stayer + many movers) and
        // the plain opening moves whole.
        P {
            name: "q3d-f6-mixed-inline-opening",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\ninline int a1() { return 1; }\ninline int a2() { return 1; }\n} }\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ]),
            views: None,
            include: vec!["b.h"],
            checks: vec![
                ("legacy::v1::s()", "s", None),
                ("legacy::v1::a1()", "a1", None),
                ("legacy::v1::a2()", "a2", None),
                ("legacy::v1::m()", "m", None),
            ],
            extra: "",
        },
        // F6 with an EMPTY first `inline` opening in a block of stayers: the
        // opening neither moves nor holds a stayer, but it stays.
        P {
            name: "q3g-f6-empty-inline-first-opening-stays",
            policy: "stay legacy::s()\n",
            files: one(vec![
                ("a.h", "#pragma once\nnamespace legacy {\ninline int s() { return 1; }\ninline namespace v1 {}\n}\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ]),
            views: None,
            include: vec!["b.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::v1::m()", "m", None)],
            extra: "",
        },
        // The same with the empty `inline` opening in its own block (AllStayers by
        // having no members at all).
        P {
            name: "q3g2-f6-empty-inline-opening-alone",
            policy: "",
            files: one(vec![
                ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {} }\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ]),
            views: None,
            include: vec!["b.h"],
            checks: vec![("legacy::v1::m()", "m", None)],
            extra: "",
        },
        // Every opening writes `inline` (no disagreement): the namespace moves in
        // part and stays in part.
        P {
            name: "q3e-all-inline-split",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { inline namespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ]),
            views: None,
            include: vec!["b.h"],
            checks: vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)],
            extra: "",
        },
        // A plain opening FIRST (the namespace is not inline at all), then an
        // inline-looking one is ill-formed; instead: the inline opening is read
        // only in one TU and absent in another.
        P {
            name: "q3f-inline-opening-in-one-tu",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
                ("b.h", "#pragma once\nnamespace legacy { inline namespace v1 {} }\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h", "b.h"],
            checks: vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)],
            extra: "",
        },
    ];
    run_all(&ps);
}

// ---------------------------------------------------------------------------
// Q4: header exactness and directives.

#[test]
fn zz_q4_headers() {
    let ps = vec![
        // `_Pragma` produced by a macro in a copied header (F5's class).
        P {
            name: "q4a-pragma-from-macro-in-header",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define X 1\n#define PUSHX _Pragma(\"push_macro(\\\"X\\\")\")\nnamespace legacy PUSHX {\n#undef X\n#define X 2\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#pragma pop_macro(\"X\")\nstatic_assert(X == 1);\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
            ],
            extra: "",
        },
        // `%:` digraph directive in the header.
        P {
            name: "q4b-digraph-directive-in-header",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define X 1\nnamespace legacy\n%:pragma push_macro(\"X\")\n%:undef X\n%:define X 2\n{\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#pragma pop_macro(\"X\")\nstatic_assert(X == 1);\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
            ],
            extra: "",
        },
        // A header macro redefined inside the block: the copy expands differently.
        P {
            name: "q4c-header-macro-redefined-in-body",
            policy: "stay legacy::v1::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define SEP ::\nnamespace legacy SEP v1 {\n#undef SEP\n#define SEP\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::v1::s()", "v1::s", None),
                ("legacy::v1::m()", "v1::m", None),
                ("legacy::v1::m2()", "v1::m2", None),
            ],
            extra: "",
        },
        // Same class, ABI only: a visibility attribute macro emptied inside.
        P {
            name: "q4d-attr-macro-redefined-in-body",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define VIS __attribute__((visibility(\"hidden\")))\nnamespace VIS legacy {\n#undef VIS\n#define VIS __attribute__((deprecated))\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
            ],
            extra: "",
        },
        // Comments and a line splice inside the header, splice in the name.
        P {
            name: "q4e-comment-and-splice-in-header",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\nnamespace /* c { */ leg\\\nacy // x {\n{\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
            ],
            extra: "",
        },
        // GNU attribute after the name, and `[[...]]` before it.
        P {
            name: "q4f-attrs-both-positions",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\nnamespace [[deprecated]] legacy __attribute__((visibility(\"hidden\"))) {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
            ],
            extra: "",
        },
        // A header that spans an `#if`.
        P {
            name: "q4g-header-spans-if",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "h.h",
                    "#pragma once\nnamespace legacy\n#ifdef A\n__attribute__((visibility(\"hidden\")))\n#endif\n{\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ]),
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["h.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
            ],
            extra: "",
        },
        // A `#` line inside a block comment in the header (d8b's heuristic).
        P {
            name: "q4h-hash-in-block-comment-line",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\nnamespace legacy /*\n# not a directive\n*/ {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
            ],
            extra: "",
        },
        // Owned macro header written with `inline` from an owned nested macro:
        // `owned_macro_header` lexes the def body; `INL` is an identifier there.
        P {
            name: "q4i-owned-begin-with-owned-inl",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define INL inline\n#define BEGIN_NS INL namespace legacy {\nBEGIN_NS\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
            ],
            extra: "",
        },
        // An owned NSNAME macro for the name, whose replacement is the name, in
        // a header with an attribute; NSNAME is also used elsewhere.
        P {
            name: "q4j-owned-nsname-macro-two-uses",
            policy: "stay legacy::s()\n",
            files: one(vec![
                (
                    "a.h",
                    "#pragma once\n#define NSNAME legacy\nnamespace NSNAME {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\ninline int use() { return NSNAME::s() + NSNAME::m(); }\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ]),
            views: None,
            include: vec!["a.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
            ],
            extra: "",
        },
    ];
    run_all(&ps);
}
