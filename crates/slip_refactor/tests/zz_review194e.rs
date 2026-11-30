//! Re-check e of WP-194 fix round 4: independent probes. Not part of the gate.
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

thread_local! {
    static TO: std::cell::RefCell<&'static str> = const { std::cell::RefCell::new("acme") };
}
fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", TO.with(|t| *t.borrow())).unwrap()
}
fn moved_ns() -> &'static str {
    TO.with(|t| *t.borrow())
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
    for round in 0..8 {
        let r = run_inline_case(
            &format!("zz194e-{}-r{round}", p.name),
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
    let moved = if last.actual_post == pre { "legacy" } else { moved_ns() };
    let all: Vec<&str> = p.checks.iter().map(|c| c.0).collect();
    let mut bad = Vec::new();
    for (i, fl) in views.iter().enumerate() {
        let tag = format!("zz194e-chk-{}-v{i}", p.name);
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

/// Runs each probe, printing OK/FAIL; never asserts (exploration).
fn explore(ps: &[P]) {
    for p in ps {
        match probe(p) {
            Ok(s) => eprintln!("OK {}: {s}", p.name),
            Err(e) => eprintln!("FAIL {}: {e}", p.name),
        }
    }
}

const V1S: &str = "stay legacy::v1::s()\n";
const A_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n";
const C_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n";
const D_H: &str =
    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n";
const ORD_A: &str = "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n";
const ORD_B: &str = "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n";

// ---------------------------------------------------------------------------
// Q1: class C attacks.

#[test]
fn zz_e_q1_class_c() {
    let ps = vec![
        // E1: four observers; only d.cpp (no mover of b.h) is a culprit observer.
        pv("e1-four-observers", V1S, vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n#ifdef B\ninline int n() { return 5; }\n#endif\n#ifdef C\ninline int o() { return 6; }\n#endif\n} }\n"),
            ("chk.h", "#include \"a.h\"\n#if defined(A) || defined(B) || defined(C)\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#if !defined(A) && !defined(B) && !defined(C)\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_A), ("c.cpp", ORD_A), ("d.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec!["-DB"]), ("c.cpp", vec!["-DC"]), ("d.cpp", vec![])]),
            vec!["chk.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::n()", "n", Some("B")), ("legacy::v1::o()", "o", Some("C")), ("legacy::v1::m3()", "m3", None)],
            "", "refuse(inline_reopening) b.h:2:20 pin legacy::v1::m(), legacy::v1::n(), legacy::v1::o()"),
        // E2: b.h's root is Mixed: it moves in a.cpp (m) and holds only a stayer in b.cpp.
        pv("e2-root-moves-in-one-allstayers-in-other", "stay legacy::v1::s()\nstay legacy::v1::s2()\n", vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\ninline int s2() { return 8; }\n} }\n"),
            ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::s2()", "s2", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::m3()", "m3", None)],
            "", "refuse(inline_reopening) b.h:2:20 pin legacy::v1::m()"),
        // E3: the inline namespace's first declaration is read-only (dep/r.h);
        // b.h's plain reopening holds a mover only under -DA (pass 1).
        pv("e3-readonly-first-inline", "", vec![
            ("dep/r.h", "#pragma once\nnamespace legacy { inline namespace v1 { inline int r() { return 9; } } }\n"),
            ("dep/d.h", D_H),
            ("b.h", "#pragma once\n#include <r.h>\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n"),
            ("a.cpp", "#include \"b.h\"\n#include <d.h>\n"),
            ("b.cpp", "#include \"b.h\"\n#include <d.h>\n"),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["b.h", "d.h"],
            vec![("legacy::v1::m()", "m", Some("A"))],
            "inline auto zz_r = &legacy::v1::r;\n", "refuse(inline_reopening) b.h:3:20 pin legacy::v1::m()"),
        // E4a: the culprit opening is in a file included inside its root.
        pv("e4a-culprit-in-file-included-in-root", V1S, vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("inner.h", "namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n"),
            ("b.h", "#pragma once\nnamespace legacy {\n#include \"inner.h\"\n}\n"),
            ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::m3()", "m3", None)],
            "", ""),
        // E4b: the culprit opening is written by a macro defined in another header.
        pv("e4b-culprit-opening-from-macro-in-other-file", V1S, vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("mac.h", "#pragma once\n#define OPEN_V1 namespace v1 {\n"),
            ("b.h", "#pragma once\n#include \"mac.h\"\nnamespace legacy { OPEN_V1\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n"),
            ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::m3()", "m3", None)],
            "", ""),
        // E6: the culprit's root holds another mover (x) that the culprit
        // observer parses: moverless_opening_pins takes this unit's root movers
        // first, so round 1 pins x (which does not cure), round 2 pins m.
        pv("e6-local-root-mover-pinned-first", V1S, vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("b.h", "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n"),
            ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::x()", "x", None), ("legacy::v1::m()", "v1::m", Some("A")), ("legacy::v1::m3()", "v1::m3", None)],
            "", "refuse(inline_reopening) b.h:4:1 pin legacy::v1::m()"),
        // E9: the culprit opening holds a mover in the culprit observer (m, -DA)
        // and another only in the other observer (n): round 1 pins m only.
        pv("e9-culprit-local-movers-partial", V1S, vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#else\ninline int n() { return 5; }\n#endif\n} }\n"),
            ("chk.h", "#include \"a.h\"\n#ifndef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifdef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_B), ("b.cpp", ORD_A),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::n()", "n", Some("NOTA")), ("legacy::v1::m3()", "m3", None)],
            "", "refuse(inline_reopening) b.h:2:20 pin legacy::v1::m(), legacy::v1::n()"),
    ];
    explore(&ps);
}

// ---------------------------------------------------------------------------
// Q1: W2 (`nested_opening`, `pin none`) under `--to acme::v2`.

#[test]
fn zz_e_q1_w2_nested_opening() {
    TO.with(|t| *t.borrow_mut() = "acme::v2");
    let inl = "#pragma once\ninline namespace legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n";
    let attr = "#pragma once\n#ifdef A\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\nnamespace ATTR legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n";
    let checks = vec![("legacy::m()", "m", None), ("legacy::s()", "s", None)];
    let ps = vec![
        pv("w2a-inline-root-mixed", "stay legacy::s()\n", vec![("a.h", inl), ("a.cpp", "#include \"a.h\"\n")], None, vec!["a.h"], checks.clone(), "", ""),
        pv("w2a-inline-root-mixed-pinned", "stay legacy::s()\nstay legacy::m()\n", vec![("a.h", inl), ("a.cpp", "#include \"a.h\"\n")], None, vec!["a.h"], checks.clone(), "", ""),
        pv("w2b-attr-in-one-view", "", vec![("a.h", attr), ("a.cpp", "#include \"a.h\"\n"), ("b.cpp", "#include \"a.h\"\n")],
            Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["a.h"], checks.clone(), "", ""),
        pv("w2b-attr-in-one-view-pinned", "stay legacy::s()\nstay legacy::m()\n", vec![("a.h", attr), ("a.cpp", "#include \"a.h\"\n"), ("b.cpp", "#include \"a.h\"\n")],
            Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["a.h"], checks.clone(), "", ""),
    ];
    explore(&ps);
}

#[test]
fn zz_e_q1_class_c_clang() {
    let ps = vec![
        pv("e6c-local-root-mover-pinned-first", V1S, vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("b.h", "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n"),
            ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "v1::s", None), ("legacy::x()", "x", None), ("legacy::v1::m()", "v1::m", Some("A")), ("legacy::v1::m3()", "v1::m3", None)],
            "", ""),
        pv("e9c-culprit-local-movers-partial", V1S, vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#else\ninline int n() { return 5; }\n#endif\n} }\n"),
            ("chk.h", "#include \"a.h\"\n#ifndef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifdef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_B), ("b.cpp", ORD_A),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::m3()", "m3", None)],
            "", ""),
        // E6 with x pinned by hand only (round 1's pin): still refused.
        pv("e6x-only-x-pinned", "stay legacy::v1::s()\nstay legacy::x()\n", vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("b.h", "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n"),
            ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "v1::s", None), ("legacy::x()", "x", None), ("legacy::v1::m()", "v1::m", Some("A")), ("legacy::v1::m3()", "v1::m3", None)],
            "", ""),
        // E6 with only m pinned (the minimal cure): x moves, clang ok?
        pv("e6m-only-m-pinned", "stay legacy::v1::s()\nstay legacy::v1::m()\n", vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("b.h", "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n"),
            ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "v1::s", None), ("legacy::x()", "x", None), ("legacy::v1::m()", "v1::m", Some("A")), ("legacy::v1::m3()", "v1::m3", None)],
            "", ""),
        // E8: one owned macro invocation writes two roots (one empty, one with a
        // mover): both culprits share the anchor.
        pv("e8-two-roots-one-anchor", V1S, vec![
            ("a.h", A_H), ("dep/d.h", D_H),
            ("mac.h", "#pragma once\n#define TWO_V1 namespace legacy { namespace v1 { } } namespace legacy { namespace v1 { inline int m() { return 2; } } }\n"),
            ("b.h", "#pragma once\n#include \"mac.h\"\nTWO_V1\n"),
            ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n"),
        ], None, vec!["a.h", "b.h", "d.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", None)],
            "", ""),
    ];
    explore(&ps);
}

const E6_B: &str = "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n";

#[test]
fn zz_e_dbg_e6() {
    let files = [("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H), ("b.h", E6_B), ("a.cpp", ORD_A), ("b.cpp", ORD_B)];
    let both: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("b.cpp", &[])];
    let a_only: &[(&str, &[&str])] = &[("a.cpp", &["-DA"])];
    let b_only: &[(&str, &[&str])] = &[("b.cpp", &[])];
    dbg("dbg-e6-m-pinned-both", "stay legacy::v1::s()\nstay legacy::v1::m()\n", &files, Some(both));
    dbg("dbg-e6-m-pinned-a", "stay legacy::v1::s()\nstay legacy::v1::m()\n", &files, Some(a_only));
    dbg("dbg-e6-m-pinned-b", "stay legacy::v1::s()\nstay legacy::v1::m()\n", &files, Some(b_only));
    dbg("dbg-e6-nothing-b", "stay legacy::v1::s()\n", &files, Some(b_only));
}

#[test]
fn zz_e_q1_class_c_more() {
    let ps = vec![
        // E10: the culprit opening's only mover is declared in a file included
        // inside it (b.h's v1 body includes inner.h), only under -DA.
        pv("e10-mover-in-file-included-in-culprit", V1S, vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("inner.h", "#ifdef A\ninline int m() { return 2; }\n#endif\n"),
            ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\n#include \"inner.h\"\n} }\n"),
            ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::m3()", "m3", None)],
            "", ""),
        // E11: the culprit is a nested-form opening (`namespace legacy::v1 {`),
        // its root sharing its offset.
        pv("e11-nested-form-culprit", V1S, vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("b.h", "#pragma once\nnamespace legacy::v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n"),
            ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "s", None), ("legacy::v1::m()", "m", Some("A")), ("legacy::v1::m3()", "m3", None)],
            "", "refuse(inline_reopening) b.h:2:1 pin legacy::v1::m()"),
        // E12: the culprit's root mover (x) is only in the other observer, and the
        // culprit observer parses another mover (y) of the root: round 1 pins y.
        pv("e12-root-movers-split-across-observers", V1S, vec![
            ("a.h", A_H), ("c.h", C_H), ("dep/d.h", D_H),
            ("b.h", "#pragma once\nnamespace legacy {\n#ifdef A\ninline int x() { return 7; }\n#else\ninline int y() { return 8; }\n#endif\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n"),
            ("chk.h", "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n"),
            ("a.cpp", ORD_A), ("b.cpp", ORD_B),
        ], Some(vec![("a.cpp", vec!["-DA"]), ("b.cpp", vec![])]), vec!["chk.h"],
            vec![("legacy::v1::s()", "v1::s", None), ("legacy::x()", "x", Some("A")), ("legacy::v1::m()", "v1::m", Some("A")), ("legacy::v1::m3()", "v1::m3", None)],
            "", ""),
    ];
    explore(&ps);
}

/// FU: `opening_body_bounds` peeks the bytes for `{`/`}`; a digraph body.
#[test]
fn zz_e_fu_digraph_body() {
    let ps = vec![
        pv("e13-digraph-braces-mixed", "stay legacy::s()\n", vec![
            ("a.h", "#pragma once\nnamespace legacy <%\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n%>\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], None, vec!["a.h"],
            vec![("legacy::s()", "s", None), ("legacy::m()", "m", None), ("legacy::m2()", "m2", None)], "", ""),
        pv("e13b-digraph-braces-stayer-first", "stay legacy::s()\n", vec![
            ("a.h", "#pragma once\nnamespace legacy <%\ninline int s() { return 0; }\ninline int m() { return 0; }\n%>\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], None, vec!["a.h"],
            vec![("legacy::s()", "s", None), ("legacy::m()", "m", None)], "", ""),
        pv("e13c-digraph-nested-stayer-last", "stay legacy::v1::s()\n", vec![
            ("a.h", "#pragma once\nnamespace legacy <% namespace v1 <%\ninline int m() { return 0; }\ninline int s() { return 0; }\n%> %>\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ], None, vec!["a.h"],
            vec![("legacy::v1::s()", "v1::s", None), ("legacy::v1::m()", "v1::m", None)], "", ""),
    ];
    explore(&ps);
}

/// Q3: v8 without a first-round expectation (to run on pre-round-4 code).
#[test]
fn zz_e_q3_v8() {
    let ps = vec![pv("q3-v8", "stay legacy::s()\n", vec![
        ("a.h", "#pragma once\nnamespace legacy {\ninline int s() { return 1; }\n}\n"),
        ("b.h", "#pragma once\nnamespace legacy {\ninline int x() { return 0; }\nnamespace v1 {\n}\n}\n"),
        ("dep/d.h", D_H),
        ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n"),
    ], None, vec!["a.h", "b.h", "d.h"], vec![("legacy::s()", "s", None), ("legacy::x()", "x", None)], "", "")];
    explore(&ps);
}
