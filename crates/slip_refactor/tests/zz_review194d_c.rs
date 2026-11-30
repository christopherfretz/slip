//! Re-check c of WP-194 fix round 2: independent probes. Not part of the gate.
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
    /// When nonempty: some first-round refusal must start with this.
    first: &'static str,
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
    for round in 0..6 {
        let r = run_inline_case(
            &format!("zz194dc-{}-r{round}", p.name),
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
    if !p.first.is_empty() && !rounds[0].rendered_refusals.iter().any(|r| r.starts_with(p.first)) {
        eprintln!("PROBE|{}|FIRST|want {:?}|{summary}", p.name, p.first);
        eprintln!("POST {}:\n{}", p.name, dump_post(rounds.last().unwrap()));
        return Err(format!("first round lacks {:?}: {summary}", p.first));
    }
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
        let tag = format!("zz194dc-chk-{}-v{i}", p.name);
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


fn p(
    name: &'static str,
    policy: &'static str,
    files: Vec<(&'static str, &'static str)>,
    checks: Vec<Chk>,
    first: &'static str,
) -> P {
    let include = vec![files.iter().rev().find(|f| f.0.ends_with(".h")).map_or("a.h", |f| f.0)];
    P { name, policy, files, views: None, include, checks, extra: "", first }
}

const SM: &str = "stay legacy::s()\n";
const V1S: &str = "stay legacy::v1::s()\n";

// ---------------------------------------------------------------------------
// Q2: class D, a copied header must mean what its source meant.

#[test]
fn zz_c_q2_class_d() {
    let v1c: Vec<Chk> = vec![
        ("legacy::v1::s()", "v1::s", None),
        ("legacy::v1::m()", "v1::m", None),
        ("legacy::v1::m2()", "v1::m2", None),
    ];
    let plain: Vec<Chk> =
        vec![("legacy::s()", "s", None), ("legacy::m()", "m", None), ("legacy::m2()", "m2", None)];
    let ps = vec![
        // An identifier of the header that is no macro at the header becomes one
        // before the copy point (no expansion in the header at all).
        p(
            "d1-ident-becomes-macro-nested-form",
            V1S,
            vec![
                ("a.h", "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            v1c.clone(),
            "",
        ),
        p(
            "d1b-ident-becomes-macro-nested-opening",
            V1S,
            vec![
                ("a.h", "#pragma once\nnamespace legacy {\nnamespace v1 {\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n}\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            v1c.clone(),
            "",
        ),
        // A header macro's argument token becomes a macro (the macro itself is unchanged).
        p(
            "d2-arg-token-becomes-macro",
            V1S,
            vec![
                ("a.h", "#pragma once\n#define NM(x) x\nnamespace legacy::NM(v1) {\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            v1c.clone(),
            "",
        ),
        // A name in a header macro's replacement list becomes a macro.
        p(
            "d7-replacement-ident-becomes-macro",
            "stay legacy::NS1::s()\n",
            vec![
                ("a.h", "#pragma once\n#define NSX NS1\nnamespace legacy::NSX {\ninline int m() { return 0; }\n#define NS1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef NS1\n}\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            vec![
                ("legacy::NS1::s()", "NS1::s", None),
                ("legacy::NS1::m()", "NS1::m", None),
                ("legacy::NS1::m2()", "NS1::m2", None),
            ],
            "",
        ),
        // Redefinition by a header included at depth 2 between `{` and the copy point.
        p(
            "d3-depth2-include-redefines",
            "stay legacy::v1::s()\n",
            vec![
                ("c.h", "#undef NS1\n#define NS1 v2\n"),
                ("b.h", "#include \"c.h\"\n"),
                ("a.h", "#pragma once\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#include \"b.h\"\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            v1c.clone(),
            "refuse(directive)",
        ),
        // Depth 3, with the redefining header behind a `#pragma once` header.
        p(
            "d3b-depth3-include-redefines",
            "stay legacy::v1::s()\n",
            vec![
                ("d.h", "#undef NS1\n#define NS1 v2\n"),
                ("c.h", "#pragma once\n#include \"d.h\"\n"),
                ("b.h", "#include \"c.h\"\n"),
                ("a.h", "#pragma once\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#include \"b.h\"\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            v1c.clone(),
            "refuse(directive)",
        ),
        // push_macro without pop: nothing changes; the copy is fine.
        p(
            "d4a-push-without-pop",
            SM,
            vec![
                ("a.h", "#pragma once\n#define VIS __attribute__((visibility(\"hidden\")))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#pragma push_macro(\"VIS\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            plain.clone(),
            "",
        ),
        // pop then redefine.
        p(
            "d4b-pop-then-redefine",
            "stay legacy::v1::s()\n",
            vec![
                ("a.h", "#pragma once\n#define NS1 v0\n#pragma push_macro(\"NS1\")\n#undef NS1\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#pragma pop_macro(\"NS1\")\n#undef NS1\n#define NS1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            v1c.clone(),
            "refuse(directive)",
        ),
        // A push/pop pair that restores the same definition (over-refusal allowed).
        p(
            "d4c-push-pop-same",
            "stay legacy::v1::s()\n",
            vec![
                ("a.h", "#pragma once\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#pragma push_macro(\"NS1\")\n#undef NS1\n#define NS1 v9\n#pragma pop_macro(\"NS1\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            v1c.clone(),
            "",
        ),
        // `_Pragma("pop_macro")` written in the body (not a directive line).
        p(
            "d4d-pragma-operator-pop-in-body",
            "stay legacy::v2::s()\n",
            vec![
                ("a.h", "#pragma once\n#define NS1 v1\n#pragma push_macro(\"NS1\")\n#undef NS1\n#define NS1 v2\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n_Pragma(\"pop_macro(\\\"NS1\\\")\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            vec![
                ("legacy::v2::s()", "v2::s", None),
                ("legacy::v2::m()", "v2::m", None),
                ("legacy::v2::m2()", "v2::m2", None),
            ],
            "refuse(directive)",
        ),
        // `_Pragma("push_macro")` written directly in the header bytes (B4's shape).
        p(
            "d4e-direct-pragma-in-header",
            SM,
            vec![
                ("a.h", "#pragma once\n#define X 1\nnamespace legacy _Pragma(\"push_macro(\\\"X\\\")\") {\n#undef X\n#define X 2\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#pragma pop_macro(\"X\")\nstatic_assert(X == 1);\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            plain.clone(),
            "refuse(directive)",
        ),
        // Builtins in a header: `__FILE__` and `__COUNTER__`.
        p(
            "d6a-file-builtin",
            SM,
            vec![
                ("a.h", "#pragma once\nnamespace [[deprecated(__FILE__)]] legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            plain.clone(),
            "",
        ),
        p(
            "d6b-counter-builtin",
            "stay legacy::v0::s()\n",
            vec![
                ("a.h", "#pragma once\n#define CAT2(a, b) a##b\n#define CAT(a, b) CAT2(a, b)\nnamespace legacy::CAT(v, __COUNTER__) {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            vec![
                ("legacy::v0::s()", "v0::s", None),
                ("legacy::v0::m()", "v0::m", None),
                ("legacy::v0::m2()", "v0::m2", None),
            ],
            "",
        ),
        // A nested expansion of the header redefined.
        p(
            "d8-nested-expansion-redefined",
            "stay legacy::v1::s()\n",
            vec![
                ("a.h", "#pragma once\n#define NS1 v1\n#define NSX NS1\nnamespace legacy::NSX {\ninline int m() { return 0; }\n#undef NS1\n#define NS1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            v1c.clone(),
            "refuse(directive)",
        ),
    ];
    run_all(&ps);
}

/// Class D per observer: a redefinition in one `-D` view only; and a header
/// macro whose definition differs only by view (no change in the body: copies).
#[test]
fn zz_c_q2_class_d_views() {
    let ps = vec![
        P {
            name: "d5-redefined-in-one-view",
            policy: "stay legacy::v1::s()\n",
            files: vec![
                ("a.h", "#pragma once\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#ifdef B\n#undef NS1\n#define NS1 v2\n#endif\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n"),
                ("a.cpp", "#include \"a.h\"\n"),
                ("b.cpp", "#include \"a.h\"\n"),
            ],
            views: Some(vec![("a.cpp", vec!["-DB"]), ("b.cpp", vec![])]),
            include: vec!["a.h"],
            checks: vec![
                ("legacy::v1::s()", "v1::s", None),
                ("legacy::v1::m()", "v1::m", None),
                ("legacy::v1::m2()", "v1::m2", None),
            ],
            extra: "",
            first: "refuse(directive)",
        },
        P {
            name: "d5b-header-macro-differs-by-view-unchanged",
            policy: "stay legacy::s()\n",
            files: vec![
                ("a.h", "#pragma once\n#ifdef A\n#define VIS __attribute__((visibility(\"hidden\")))\n#else\n#define VIS\n#endif\nnamespace VIS legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
                ("a.cpp", "#include \"a.h\"\n"),
                ("b.cpp", "#include \"a.h\"\n"),
            ],
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["a.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None), ("legacy::m2()", "m2", None)],
            extra: "",
            first: "",
        },
    ];
    run_all(&ps);
}

// ---------------------------------------------------------------------------
// Q3: the first-opening rule.

#[test]
fn zz_c_q3_first_opening() {
    let ps = vec![
        // A `#define FI inline` line right before a plain opening: the token before
        // `namespace` in the file's bytes is `inline`, but the opening is plain.
        p(
            "f1-directive-line-ends-in-inline",
            V1S,
            vec![
                ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#define FI inline\nnamespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)],
            "",
        ),
        // The same through a skipped group holding `inline`.
        p(
            "f1b-skipped-group-holds-inline",
            V1S,
            vec![
                ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\ninline\n#endif\nnamespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)],
            "",
        ),
        // Pass 1 (`from_first_readonly`): the first opening is read-only and inline;
        // the owned plain opening after it is preceded by a `#define ... inline` line.
        p(
            "f1c-readonly-first-directive-inline",
            V1S,
            vec![
                ("dep/ro.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
                ("b.h", "#pragma once\n#include <ro.h>\nnamespace legacy {\n#define FI inline\nnamespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)],
            "",
        ),
        // Nested form with `inline` from a macro (`namespace legacy::INL v1`): the
        // first opening is inline, but the token before the name is `INL`.
        p(
            "f7-nested-form-macro-inline",
            V1S,
            vec![
                ("a.h", "#pragma once\n#define INL inline\nnamespace legacy::INL v1 {\ninline int m() { return 1; }\n}\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy::v1 {\ninline int s() { return 2; }\n}\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)],
            "",
        ),
        // Nested form `namespace legacy::inline v1` first and staying, plain moves.
        p(
            "f6-nested-form-inline-stays",
            V1S,
            vec![
                ("a.h", "#pragma once\nnamespace legacy::inline v1 {\ninline int s() { return 1; }\n}\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy::v1 {\ninline int m() { return 2; }\n}\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)],
            "refuse(inline_reopening)",
        ),
    ];
    run_all(&ps);
}

/// Q3: two units order the openings differently; the first opening exists in one
/// observer only.
#[test]
fn zz_c_q3_first_opening_units() {
    let ps = vec![
        P {
            name: "f2-units-order-openings-differently",
            policy: V1S,
            files: vec![
                ("x.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
                ("y.h", "#pragma once\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("z.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n"),
                ("all.h", "#pragma once\n#include \"x.h\"\n#include \"z.h\"\n#include \"y.h\"\n"),
                ("a.cpp", "#include \"x.h\"\n#include \"y.h\"\n"),
                ("b.cpp", "#include \"z.h\"\n#include \"y.h\"\n#include \"x.h\"\n"),
            ],
            views: None,
            include: vec!["all.h"],
            checks: vec![
                ("legacy::v1::s()", "s", None),
                ("legacy::v1::m()", "m", None),
                ("legacy::v1::m3()", "m3", None),
            ],
            extra: "",
            first: "",
        },
        P {
            name: "f3-first-inline-opening-in-one-view",
            policy: "stay legacy::v1::s()\n",
            files: vec![
                ("a.h", "#pragma once\nnamespace legacy {\n#ifdef A\ninline namespace v1 { inline int s() { return 1; } }\n#endif\n}\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["b.h"],
            checks: vec![
                ("legacy::v1::s()", "s", Some("A")),
                ("legacy::v1::m()", "m", Some("A")),
                ("legacy::v1::m()", "v1::m", None),
            ],
            extra: "",
            first: "",
        },
        P {
            name: "f3b-inline-header-included-under-condition",
            policy: "stay legacy::v1::s()\n",
            files: vec![
                ("i.h", "#pragma once\nnamespace legacy { inline namespace v1 { inline int s() { return 1; } } }\n"),
                ("b.h", "#pragma once\n#ifdef A\n#include \"i.h\"\n#endif\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n#ifndef A\nnamespace legacy { namespace v1 { inline int s() { return 3; } } }\n#endif\n"),
                ("a.cpp", "#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["b.h"],
            checks: vec![
                ("legacy::v1::s()", "v1::s", None),
                ("legacy::v1::m()", "m", Some("A")),
                ("legacy::v1::m()", "v1::m", None),
            ],
            extra: "",
            first: "",
        },
    ];
    run_all(&ps);
}

// ---------------------------------------------------------------------------
// Q4: keep-whole from the basis (kind 41, `hides_group`, `conditional_split`).

#[test]
fn zz_c_q4_keep_whole() {
    let pre = "#define PRE static_assert(true); inline int\n";
    let _ = pre;
    let ps = vec![
        // Movers only in a header included at member level; the stayer is crossing.
        p(
            "k1-movers-in-member-include-crossing-stayer",
            SM,
            vec![
                ("inner.h", "inline int m() { return 0; }\n"),
                ("a.h", "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\n#include \"inner.h\"\nPRE s() { return 0; }\n}\n"),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)],
            "",
        ),
        // Nested hidden groups: an outer group parsed in view A, an inner one never.
        P {
            name: "k2-nested-hidden-groups",
            policy: SM,
            files: vec![
                ("h.h", "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#ifdef A\ninline int a() { return 0; }\n#if 0\ninline int hidden() { return 0; }\n#endif\n#endif\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["h.h"],
            checks: vec![
                ("legacy::s()", "s", None),
                ("legacy::m()", "m", None),
                ("legacy::m2()", "m2", None),
                ("legacy::a()", "a", Some("A")),
            ],
            extra: "",
            first: "",
        },
        // A group one view parses holding no member (a static_assert), only stayers,
        // and a header the wrap cannot copy (a directive in it): nothing to move.
        P {
            name: "k3-parsed-group-without-member-residue",
            policy: SM,
            files: vec![
                ("h.h", "#pragma once\nnamespace legacy\n#define X 1\n{\n#ifdef A\nstatic_assert(true);\n#endif\ninline int s() { return 0; }\n}\n"),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["h.h"],
            checks: vec![("legacy::s()", "s", None)],
            extra: "",
            first: "",
        },
        P {
            name: "k3b-parsed-group-only-define-residue",
            policy: SM,
            files: vec![
                ("h.h", "#pragma once\nnamespace legacy\n#define X 1\n{\n#ifdef A\n#define Y 1\n#endif\ninline int s() { return 0; }\n}\n"),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["h.h"],
            checks: vec![("legacy::s()", "s", None)],
            extra: "",
            first: "",
        },
        // An empty `#if 0` group (a comment only) and only stayers: nothing moves.
        p(
            "k4-empty-if0-only-stayers",
            SM,
            vec![
                ("h.h", "#pragma once\nnamespace legacy\n#define X 1\n{\n#if 0\n// nothing\n#endif\ninline int s() { return 0; }\n}\n"),
                ("a.cpp", "#include \"h.h\"\n"),
            ],
            vec![("legacy::s()", "s", None)],
            "",
        ),
        // `conditional_split` in one observer only (the member starts inside a group
        // in view A), with a mover elsewhere in the root.
        P {
            name: "k5-conditional-split-one-observer",
            policy: SM,
            files: vec![
                ("h.h", "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#ifdef A\nstatic_assert(true); inline\n#endif\nint s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["h.h"],
            checks: vec![("legacy::s()", "s", None), ("legacy::m()", "m", None), ("legacy::m2()", "m2", None)],
            extra: "",
            first: "",
        },
        // The same with no mover anywhere and a hidden group.
        P {
            name: "k5b-conditional-split-one-observer-hidden-no-mover",
            policy: SM,
            files: vec![
                ("h.h", "#pragma once\nnamespace legacy {\n#if 0\ninline int hidden() { return 0; }\n#endif\n#ifdef A\nstatic_assert(true); inline\n#endif\nint s() { return 0; }\n}\n"),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]),
            include: vec!["h.h"],
            checks: vec![("legacy::s()", "s", None)],
            extra: "",
            first: "",
        },
    ];
    run_all(&ps);
}

fn dbg_run(name: &str, policy: &str, files: &[(&'static str, &'static str)]) {
    match run_inline_case(name, rule(), policy, files, &[], "verified", &[], None) {
        Ok(r) => eprintln!(
            "DBG {name} policy={policy:?} fold_error={:?} refusals={:?}\n{}",
            r.fold_error,
            r.rendered_refusals,
            dump_post(&r)
        ),
        Err(e) => eprintln!("DBG {name} policy={policy:?} driver error {e}"),
    }
}

#[test]
fn zz_c_dbg_f1b() {
    let files = [
        ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
        ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\ninline\n#endif\nnamespace v1 {\ninline int m() { return 2; }\n} }\n"),
        ("a.cpp", "#include \"b.h\"\n"),
    ];
    dbg_run("dbg-f1b-r0", V1S, &files);
    dbg_run("dbg-f1b-r1", "stay legacy::v1::s()\nstay legacy::v1::m()\n", &files);
    // Without the `inline` in the group: a hidden group alone.
    let files2 = [
        ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
        ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int m() { return 2; }\n} }\n"),
        ("a.cpp", "#include \"b.h\"\n"),
    ];
    dbg_run("dbg-f1b2-r0", V1S, &files2);
    dbg_run("dbg-f1b2-r1", "stay legacy::v1::s()\nstay legacy::v1::m()\n", &files2);
}

// ---------------------------------------------------------------------------
// Q4/Q7: a mixed root with no mover anywhere (a hidden group).

#[test]
fn zz_c_q4_hidden_group_no_mover() {
    let ps = vec![
        // Nothing moves; a hidden group in a root whose nested opening is a plain
        // reopening of an inline namespace.
        p(
            "h1-hidden-group-plain-reopening-of-inline-nothing-moves",
            "stay legacy::v1::s()\nstay legacy::v1::t()\n",
            vec![
                ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int t() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::t()", "t", None)],
            "",
        ),
        // The same reached by the cure loop (round 0 pins the mover m).
        p(
            "h2-hidden-group-plain-reopening-of-inline-cure",
            V1S,
            vec![
                ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int m() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)],
            "refuse(inline_reopening)",
        ),
        // A mover directly in the root, a plain reopening of the inline namespace
        // holding a stayer, and a hidden group.
        p(
            "h3-hidden-group-root-mover-plain-reopening-stayer",
            "stay legacy::v1::s()\nstay legacy::v1::t()\n",
            vec![
                ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
                ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\ninline int x() { return 3; }\nnamespace v1 {\ninline int t() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::t()", "t", None), ("legacy::x()", "x", None)],
            "",
        ),
        // Control: the same hidden group, plain namespace (not inline), nothing moves.
        p(
            "h4-hidden-group-plain-nothing-moves",
            "stay legacy::v1::t()\n",
            vec![
                ("b.h", "#pragma once\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int t() { return 2; }\n} }\n"),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            vec![("legacy::v1::t()", "v1::t", None)],
            "",
        ),
    ];
    run_all(&ps);
}
