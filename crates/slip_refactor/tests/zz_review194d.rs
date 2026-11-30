//! Re-check d of WP-194 fix round 3: independent probes. Not part of the gate.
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
            &format!("zz194d-{}-r{round}", p.name),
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
        let tag = format!("zz194d-chk-{}-v{i}", p.name);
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

fn pv(
    name: &'static str,
    policy: &'static str,
    files: Vec<(&'static str, &'static str)>,
    views: Option<Vec<(&'static str, Vec<&'static str>)>>,
    include: Vec<&'static str>,
    checks: Vec<Chk>,
    extra: &'static str,
    first: &'static str,
) -> P {
    P { name, policy, files, views, include, checks, extra, first }
}

fn v1c() -> Vec<Chk> {
    vec![
        ("legacy::v1::s()", "v1::s", None),
        ("legacy::v1::m()", "v1::m", None),
        ("legacy::v1::m2()", "v1::m2", None),
    ]
}

fn nsc(ns: &'static str) -> Vec<Chk> {
    match ns {
        "C" => vec![
            ("legacy::C::s()", "C::s", None),
            ("legacy::C::m()", "C::m", None),
            ("legacy::C::m2()", "C::m2", None),
        ],
        "B" => vec![
            ("legacy::B::s()", "B::s", None),
            ("legacy::B::m()", "B::m", None),
            ("legacy::B::m2()", "B::m2", None),
        ],
        "F" => vec![
            ("legacy::F::s()", "F::s", None),
            ("legacy::F::m()", "F::m", None),
            ("legacy::F::m2()", "F::m2", None),
        ],
        "v2" => vec![
            ("legacy::v2::s()", "v2::s", None),
            ("legacy::v2::m()", "v2::m", None),
            ("legacy::v2::m2()", "v2::m2", None),
        ],
        _ => vec![("legacy::s()", "s", None), ("legacy::m()", "m", None), ("legacy::m2()", "m2", None)],
    }
}

// ---------------------------------------------------------------------------
// Q2: class D attacks.

#[test]
fn zz_d_q2_class_d() {
    let ps = vec![
        // An argument of a function-like expansion that is a macro at the opening and
        // is undefined before the copy point.
        p("q2a1-arg-macro-undefined", V1S, vec![
            ("a.h", "#pragma once\n#define NM(x) x\n#define V v1\nnamespace legacy::NM(V) {\ninline int m() { return 0; }\n#undef V\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], v1c(), "refuse(directive)"),
        // A function-like macro with no argument tokens redefined.
        p("q2a2-empty-arg-funclike-redefined", V1S, vec![
            ("a.h", "#pragma once\n#define NM() v1\nnamespace legacy::NM() {\ninline int m() { return 0; }\n#undef NM\n#define NM() v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef NM\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], v1c(), "refuse(directive)"),
        // Depth 2: a body names an identifier that is no macro at the opening; a
        // body of a nested expansion names one that becomes a macro.
        p("q2b1-depth2-body-ident-becomes-macro", "stay legacy::C::s()\n", vec![
            ("a.h", "#pragma once\n#define A B\n#define B C\nnamespace legacy::A {\ninline int m() { return 0; }\n#define C v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef C\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc("C"), "refuse(directive)"),
        p("q2b2-depth1-undefined-intermediate-defined", "stay legacy::B::s()\n", vec![
            ("a.h", "#pragma once\n#define A B\nnamespace legacy::A {\ninline int m() { return 0; }\n#define B v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef B\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc("B"), "refuse(directive)"),
        // A function-like macro named in a body but not invoked (next token `{`),
        // redefined object-like.
        p("q2b3-uninvoked-funclike-in-body-redefined", "stay legacy::F::s()\n", vec![
            ("a.h", "#pragma once\n#define F(x) x\n#define A F\nnamespace legacy::A {\ninline int m() { return 0; }\n#undef F\n#define F v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef F\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc("F"), "refuse(directive)"),
        // Depth 3, the innermost redefined.
        p("q2b4-depth3-innermost-redefined", V1S, vec![
            ("a.h", "#pragma once\n#define A B\n#define B C\n#define C v1\nnamespace legacy::A {\ninline int m() { return 0; }\n#undef C\n#define C v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef C\n#define C v1\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], v1c(), "refuse(directive)"),
        // push/define/pop around the stayer: both copy points see `v1` as `v2`.
        p("q2c1-push-define-pop-around-stayer", V1S, vec![
            ("a.h", "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#pragma push_macro(\"v1\")\n#define v1 v2\ninline int s() { return 0; }\n#pragma pop_macro(\"v1\")\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], v1c(), "refuse(directive)"),
        // `#pragma pop_macro` (directive form) restores an older definition.
        p("q2c2-directive-pop-restores-older", "stay legacy::v2::s()\n", vec![
            ("a.h", "#pragma once\n#define NS1 v1\n#pragma push_macro(\"NS1\")\n#undef NS1\n#define NS1 v2\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#pragma pop_macro(\"NS1\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc("v2"), "refuse(directive)"),
        // push then pop with nothing between (over-refusal allowed; must converge).
        p("q2c3-push-pop-nothing-between", V1S, vec![
            ("a.h", "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#pragma push_macro(\"v1\")\n#pragma pop_macro(\"v1\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], v1c(), ""),
        // `#undef` of the header macro alone.
        p("q2k-undef-header-macro", V1S, vec![
            ("a.h", "#pragma once\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#undef NS1\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], v1c(), "refuse(directive)"),
        // A redefinition through a read-only header included at member level.
        p("q2i-ro-member-include-redefines", V1S, vec![
            ("dep/redef.h", "#define v1 v2\n"),
            ("a.h", "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#include <redef.h>\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], v1c(), "refuse(directive)"),
        // Respelled header of an owned macro opening, its name redefined.
        p("q2h-owned-macro-opening-name-redefined", V1S, vec![
            ("a.h", "#pragma once\n#define OPEN_V1 namespace v1 {\nnamespace legacy {\nOPEN_V1\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], v1c(), ""),
        // A nested opening in a file included at member level (chain spans files).
        p("q2e1-nested-opening-in-member-include", V1S, vec![
            ("inner.h", "namespace v1 {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.h", "#pragma once\nnamespace legacy {\ninline int x() { return 0; }\n#include \"inner.h\"\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], { let mut c = v1c(); c.push(("legacy::x()", "x", None)); c }, ""),
        // The same with the stayer at the root and the nested include all movers.
        p("q2e2-root-stayer-member-include-movers", SM, vec![
            ("inner.h", "namespace v1 {\ninline int m() { return 0; }\n}\n"),
            ("a.h", "#pragma once\nnamespace legacy {\ninline int x() { return 0; }\ninline int s() { return 0; }\n#include \"inner.h\"\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], vec![("legacy::s()", "s", None), ("legacy::x()", "x", None), ("legacy::v1::m()", "v1::m", None)], ""),
        // Attributes wholly from one expansion that itself expands another.
        p("q2f1-attr-expansion-nested-string-macro-redefined", SM, vec![
            ("a.h", "#pragma once\n#define STR \"default\"\n#define VIS __attribute__((visibility(STR)))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#undef STR\n#define STR \"hidden\"\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef STR\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc(""), "refuse(directive)"),
        p("q2f2-attr-expansion-nested-body-ident-becomes-macro", SM, vec![
            ("a.h", "#pragma once\n#define INNER visibility(\"default\")\n#define VIS __attribute__((INNER))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#define visibility )\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef visibility\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc(""), "refuse(directive)"),
        p("q2f3-attr-expansion-nested-funclike-redefined", SM, vec![
            ("a.h", "#pragma once\n#define VISF(x) visibility(x)\n#define VIS __attribute__((VISF(\"default\")))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#undef VISF\n#define VISF(x) )\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef VISF\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc(""), "refuse(directive)"),
        // `__FILE__` in an attribute of the header, `#line` in the window.
        p("q2g1-file-builtin-in-attribute", SM, vec![
            ("a.h", "#pragma once\nnamespace [[deprecated(__FILE__)]] legacy {\ninline int m() { return 0; }\n#line 40 \"other.h\"\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc(""), "refuse(directive)"),
        // `__has_cpp_attribute` in the header (legal outside `#if` in clang).
        p("q2g2-has-cpp-attribute-in-header", SM, vec![
            ("a.h", "#pragma once\n#define HC __has_cpp_attribute(nodiscard)\nnamespace [[gnu::aligned(HC ? 8 : 8)]] legacy {\ninline int m() { return 0; }\n#define nodiscard zz\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef nodiscard\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc(""), ""),
        // A redefinition that is undone before the lead copy point (over-refusal ok).
        p("q2l-define-undef-before-run", V1S, vec![
            ("a.h", "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#define v1 v2\n#undef v1\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], v1c(), ""),
        // A middle component of a three-part nested form becomes a macro.
        p("q2m-middle-component-becomes-macro", "stay legacy::mid::v1::s()\n", vec![
            ("a.h", "#pragma once\nnamespace legacy::mid::v1 {\ninline int m() { return 0; }\n#define mid zz\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef mid\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], vec![
            ("legacy::mid::v1::s()", "mid::v1::s", None),
            ("legacy::mid::v1::m()", "mid::v1::m", None),
            ("legacy::mid::v1::m2()", "mid::v1::m2", None),
        ], "refuse(directive)"),
        // A middle opening of a nested chain (`namespace legacy { namespace mid {
        // namespace v1 {`) whose name becomes a macro.
        p("q2m2-middle-opening-becomes-macro", "stay legacy::mid::v1::s()\n", vec![
            ("a.h", "#pragma once\nnamespace legacy { namespace mid { namespace v1 {\ninline int m() { return 0; }\n#define mid zz\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef mid\n} } }\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], vec![
            ("legacy::mid::v1::s()", "mid::v1::s", None),
            ("legacy::mid::v1::m()", "mid::v1::m", None),
            ("legacy::mid::v1::m2()", "mid::v1::m2", None),
        ], "refuse(directive)"),
    ];
    run_all(&ps);
}

/// Class D per observer.
#[test]
fn zz_d_q2_class_d_views() {
    let ps = vec![
        pv("q2d1-redefinition-through-guarded-include-one-view", V1S, vec![
            ("redef.h", "#define v1 v2\n"),
            ("a.h", "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#ifdef B\n#include \"redef.h\"\n#endif\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ], Some(vec![("a.cpp", vec!["-DB"]), ("b.cpp", vec![])]), vec!["a.h"], v1c(), "", "refuse(directive)"),
        // The header names a command-line macro; the window undefines it in one view.
        pv("q2d2-command-line-macro-undefined-in-one-view", V1S, vec![
            ("a.h", "#pragma once\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#ifdef B\n#undef NS1\n#endif\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ], Some(vec![("a.cpp", vec!["-DB", "-DNS1=v1"]), ("b.cpp", vec!["-DNS1=v1"])]), vec!["a.h"], v1c(), "", "refuse(macro_body)"),
    ];
    run_all(&ps);
}

// ---------------------------------------------------------------------------
// Q3: class A, HA1.

const A_H: &str = "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n";

#[test]
fn zz_d_q3_class_a() {
    let two = vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)];
    let ps = vec![
        // HA1 (a): `-Dinline=` in one view only.
        pv("q3a-command-line-inline-one-view", V1S, vec![
            ("a.h", "#pragma once\n#pragma push_macro(\"inline\")\n#undef inline\nnamespace legacy { inline namespace v1 {\nstatic int s() { return 1; }\n} }\n#pragma pop_macro(\"inline\")\n"),
            ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy::inline v1 {\nstatic int m() { return 2; }\n}\n"),
            ("a.cpp", "#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ], Some(vec![("a.cpp", vec!["-Dinline="]), ("b.cpp", vec![])]), vec!["b.h"], two.clone(), "", "refuse(inline_mismatch)"),
        // HA1 (a): the empty `inline` macro comes from a header only one TU includes.
        pv("q3c-empty-inline-in-one-tu-only", V1S, vec![
            ("a.h", A_H),
            ("def.h", "#define inline\n"),
            ("b.h", "#pragma once\nnamespace legacy::inline v1 {\nstatic int m() { return 2; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n#include \"def.h\"\n#include \"b.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
        ], None, vec!["a.h", "b.h"], two.clone(), "", ""),
        // HA1 (a): `#define inline inline` after the opening (over-refusal allowed).
        p("q3b-inline-macro-defined-after", V1S, vec![
            ("a.h", A_H),
            ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy::inline v1 {\ninline int m() { return 2; }\n}\n#define inline inline\n"),
            ("a.cpp", "#include \"b.h\"\n"),
        ], two.clone(), ""),
        // HA1 with an inline dependency first declaration and a rule-renamed root
        // nested opening written plain through `#define inline`, where the root is
        // `legacy` itself (WP-193 h1c transposed: the first declaration of
        // `legacy::v1` in a read-only header).
        p("q3d-ha1-ro-first-unqualified-call", V1S, vec![
            ("dep/ro.h", "#pragma once\nnamespace legacy { inline namespace v1 { inline int s() { return 1; } } }\n"),
            ("b.h", "#pragma once\n#include <ro.h>\n#define inline\nnamespace legacy::inline v1 {\nstatic int m() { return 2; }\n}\n#undef inline\n"),
            ("a.cpp", "#include \"b.h\"\n"),
        ], two.clone(), "refuse(inline_mismatch)"),
        // A later reopening written `inline` and read `Inline` (control).
        p("q3e-later-inline-reopening-read-inline", V1S, vec![
            ("a.h", A_H),
            ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { inline namespace v1 {\ninline int m() { return 2; }\n} }\n"),
            ("a.cpp", "#include \"b.h\"\n"),
        ], two.clone(), ""),
    ];
    run_all(&ps);
}

// ---------------------------------------------------------------------------
// Q4: class C.

#[test]
fn zz_d_q4_class_c() {
    let ps = vec![
        // A mover in one observer only (the other skips it).
        pv("q4a-mover-in-one-observer-only", SM, vec![
            ("h.h", "#pragma once\nnamespace legacy {\n#ifdef A\ninline int m() { return 0; }\n#endif\ninline int s() { return 0; }\n}\n"),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["h.h"],
            vec![("legacy::s()", "s", None), ("legacy::m()", "m", Some("A"))], "", ""),
        // A hidden group holds the only would-be mover: nothing is edited.
        p("q4b-hidden-group-only-mover", SM, vec![
            ("h.h", "#pragma once\nnamespace legacy {\n#ifdef NEVER\ninline int m() { return 0; }\n#endif\ninline int s() { return 0; }\n}\n"),
            ("a.cpp", "#include \"h.h\"\n"),
        ], vec![("legacy::s()", "s", None)], ""),
        // Inline root: the plain reopening holds its mover only in one observer.
        pv("q4d-plain-reopening-mover-in-one-observer", V1S, vec![
            ("a.h", A_H),
            ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\ninline int t() { return 3; }\n} }\n"),
            ("a.cpp", "#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["b.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::t()", "t", None)], "", ""),
        // The same with every mover only in one observer and the opening empty in the other.
        pv("q4d2-plain-reopening-only-mover-in-one-observer", V1S, vec![
            ("a.h", A_H),
            ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n"),
            ("a.cpp", "#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["b.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A"))], "", ""),
        // A header with a directive; the mover in one observer only.
        pv("q4e-directive-header-mover-in-one-observer", SM, vec![
            ("h.h", "#pragma once\nnamespace legacy\n#define X 1\n{\n#ifdef A\ninline int m() { return 0; }\n#endif\ninline int s() { return 0; }\n}\n"),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["h.h"],
            vec![("legacy::s()", "s", None), ("legacy::m()", "m", Some("A"))], "", ""),
        // Separate TUs: the mover's observer never sees the stayer's opening order.
        pv("q4f-mover-only-in-tu-that-skips-inline-first", V1S, vec![
            ("a.h", A_H),
            ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n"),
            ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ], None, vec!["a.h", "b.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)], "", ""),
    ];
    run_all(&ps);
}

fn dbg(name: &str, policy: &str, files: &[(&'static str, &'static str)], views: Option<&[(&str, &[&str])]>) {
    match run_inline_case(name, rule(), policy, files, &[], "verified", &[], views) {
        Ok(r) => eprintln!(
            "DBG {name} policy={policy:?} fold_error={:?} state={:?} refusals={:?} notes={:?}\n{}",
            r.fold_error,
            r.edit_set.as_ref().map(|e| e.state),
            r.rendered_refusals,
            r.claim_notes,
            dump_post(&r)
        ),
        Err(e) => eprintln!("DBG {name} policy={policy:?} driver error {e}"),
    }
}

const Q4D2_B: &str = "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n";
const Q4D2_B_USER: &str = "#pragma once\n#include \"a.h\"\nnamespace legacy { inline namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n";

#[test]
fn zz_d_dbg_q4d2() {
    let files = [("a.h", A_H), ("b.h", Q4D2_B), ("a.cpp", "#include \"b.h\"\n"), ("b.cpp", "#include \"b.h\"\n")];
    let a_only: &[(&str, &[&str])] = &[("a.cpp", &["-DA"])];
    let both: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("b.cpp", &[])];
    dbg("dbg-q4d2-a-only", V1S, &files, Some(a_only));
    dbg("dbg-q4d2-both", V1S, &files, Some(both));
    dbg("dbg-q4d2-both-pinned", "stay legacy::v1::s()\nstay legacy::v1::m()\n", &files, Some(both));
    let user = [("a.h", A_H), ("b.h", Q4D2_B_USER), ("a.cpp", "#include \"b.h\"\n"), ("b.cpp", "#include \"b.h\"\n")];
    dbg("dbg-q4d2-user-action", V1S, &user, Some(both));
}

/// Q7: the `pin none` user action of q4d2 applied (`inline` written on b.h's opening).
#[test]
fn zz_d_q7_user_action_cures() {
    let ps = vec![pv("q7-q4d2-user-action-applied", V1S, vec![
        ("a.h", A_H),
        ("b.h", Q4D2_B_USER),
        ("a.cpp", "#include \"b.h\"\n"),
        ("b.cpp", "#include \"b.h\"\n"),
    ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["b.h"],
        vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A"))], "", "")];
    run_all(&ps);
}

/// Own mutants D1, D2, D5: the same shapes without a `first` expectation, so a
/// silent acceptance reaches clang.
#[test]
fn zz_d_mutant_shapes() {
    let ps = vec![
        p("q2f2b-nested-body-ident-clang", SM, vec![
            ("a.h", "#pragma once\n#define INNER visibility(\"default\")\n#define VIS __attribute__((INNER))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#define visibility )\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef visibility\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc(""), ""),
        p("q2mb-middle-component-clang", "stay legacy::mid::v1::s()\n", vec![
            ("a.h", "#pragma once\nnamespace legacy::mid::v1 {\ninline int m() { return 0; }\n#define mid zz\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef mid\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], vec![
            ("legacy::mid::v1::s()", "mid::v1::s", None),
            ("legacy::mid::v1::m()", "mid::v1::m", None),
            ("legacy::mid::v1::m2()", "mid::v1::m2", None),
        ], ""),
        // An unknown GNU attribute (parentheses only, no brackets) whose argument
        // becomes a macro: Kiln drops it; only `header_bytes_plain` sees it.
        p("q2n-gnu-unknown-attribute-parens-only", SM, vec![
            ("a.h", "#pragma once\nnamespace __attribute__((frob(X))) legacy {\ninline int m() { return 0; }\n#define X )\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef X\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], nsc(""), ""),
    ];
    run_all(&ps);
}

/// Q4/Q7: the first-opening rule's `pin none` path is needed: the opening is a
/// culprit only in the observer that parses no mover of it (the other observer
/// sees an inline opening land in `acme` first), and a dependency already
/// reopens `acme::v1` inline.
#[test]
fn zz_d_q4_no_pin_path_needed() {
    let ps = vec![pv("q4g-culprit-only-in-moverless-observer", V1S, vec![
        ("a.h", A_H),
        ("c.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n"),
        ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n"),
        ("dep/d.h", "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n"),
        ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
        ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
        ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
    ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
        vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::m3()", "m3", None)], "", "")];
    run_all(&ps);
}

/// q4g traced: the only refusal is `b.cpp`'s `pin none`; pinning `a.cpp`'s mover
/// by hand cures it.
#[test]
fn zz_d_dbg_q4g() {
    let files = [
        ("a.h", A_H),
        ("c.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n"),
        ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n"),
        ("dep/d.h", "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n"),
        ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
        ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
    ];
    let both: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("b.cpp", &[])];
    let a_only: &[(&str, &[&str])] = &[("a.cpp", &["-DA"])];
    dbg("dbg-q4g-a-only", V1S, &files, Some(a_only));
    dbg("dbg-q4g-both", V1S, &files, Some(both));
    dbg("dbg-q4g-both-pin-m", "stay legacy::v1::s()\nstay legacy::v1::m()\n", &files, Some(both));
}

/// q4g with the hand pin, through clang in both views.
#[test]
fn zz_d_q4g_pinned_cures() {
    let ps = vec![pv("q4g-pinned-m", "stay legacy::v1::s()\nstay legacy::v1::m()\n", vec![
        ("a.h", A_H),
        ("c.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n"),
        ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n"),
        ("dep/d.h", "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n"),
        ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
        ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
        ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
    ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
        vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::m3()", "m3", None)], "", "")];
    run_all(&ps);
}
