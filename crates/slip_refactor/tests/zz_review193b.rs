//! Re-check b of WP-193 FR1: reviewer probes (zz_, not part of the suite).
#![allow(clippy::all, clippy::pedantic, dead_code)]

mod common;

use common::migrate_driver::{CaseResult, run_inline_case};
use slip_model::migrate::MigrateRule;
use std::collections::BTreeSet;
use std::path::PathBuf;

const OUT: &str = "/Volumes/AgentWork/slip-helper/.build/review-193/b/post";

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

type Obs<'a> = Option<&'a [(&'a str, &'a [&'a str])]>;

fn dump(name: &str, res: &CaseResult) {
    if let Some(e) = &res.fold_error {
        eprintln!("  FOLD/SETUP ERROR: {e}");
    }
    if let Some(set) = &res.edit_set {
        eprintln!(
            "  state={:?} edits={} refusals={} pins={}",
            set.state,
            set.edits.len(),
            set.refusals.len(),
            set.pins.len()
        );
        for e in &set.edits {
            eprintln!("    edit file={} lo={} hi={} pieces={:?}", e.file, e.lo, e.hi, e.pieces);
        }
        for r in &set.refusals {
            eprintln!(
                "    refusal cause={:?} reason={:?} file={:?} lo={} hi={}",
                r.cause, r.reason, r.file, r.lo, r.hi
            );
        }
        for p in &set.pins {
            eprintln!("    pinentry {:?} n={}", p.site, p.pins.len());
        }
    }
    eprintln!("  rendered={:?}", res.rendered_refusals);
    let dir = PathBuf::from(OUT).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, bytes) in &res.actual_post {
        let p = dir.join(rel);
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        std::fs::write(&p, bytes).unwrap();
        if res.edit_set.is_some() {
            let pre_changed = true;
            if pre_changed {
                eprintln!("  --- post {rel}:\n{}", String::from_utf8_lossy(bytes));
            }
        }
    }
}

/// Compiles every observer TU of the post-image with its flags.
fn compile(name: &str, res: &CaseResult, files: &[(&str, &str)], obs: Obs<'_>) -> bool {
    let dir = PathBuf::from(OUT).join(name);
    let has_dep = files.iter().any(|(k, _)| k.starts_with("dep/"));
    let tus: Vec<(String, Vec<String>)> = match obs {
        Some(o) => o
            .iter()
            .map(|(t, f)| ((*t).to_owned(), f.iter().map(|s| (*s).to_owned()).collect()))
            .collect(),
        None => files
            .iter()
            .filter(|(k, _)| k.ends_with(".cpp") && !k.starts_with("dep/"))
            .map(|(k, _)| ((*k).to_owned(), Vec::new()))
            .collect(),
    };
    let _ = res;
    let mut ok = true;
    for (tu, flags) in tus {
        let mut cmd = std::process::Command::new("clang++-19");
        cmd.args(["-std=c++20", "-fsyntax-only", "-Werror=inline-namespace-reopened-noninline"]).arg(format!("-I{}", dir.display()));
        if has_dep {
            cmd.arg(format!("-I{}/dep", dir.display()));
        }
        for f in &flags {
            cmd.arg(f);
        }
        cmd.arg(dir.join(&tu));
        let out = cmd.output().expect("clang++-19");
        if out.status.success() {
            eprintln!("  CLANG OK {tu} {flags:?}");
        } else {
            ok = false;
            eprintln!(
                "  CLANG FAIL {tu} {flags:?}:\n{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
    ok
}

/// Parses `refuse(kind) file:l:c pin a, b` lines into (none?, names).
fn pins_of(lines: &BTreeSet<String>) -> (bool, Vec<String>) {
    let mut none = false;
    let mut names = Vec::new();
    for l in lines {
        let Some(idx) = l.find(" pin ") else { continue };
        let tail = &l[idx + 5..];
        if tail == "none" {
            none = true;
            continue;
        }
        for n in tail.split(", ") {
            names.push(n.to_owned());
        }
    }
    (none, names)
}

/// Runs the case to a fixed point of `--pin`: each round's pins join the
/// policy as stays. Stops when no refusal, a `pin none`, or no new pins.
fn pin_loop(
    name: &str,
    r: MigrateRule,
    base_policy: &str,
    files: &[(&str, &str)],
    obs: Obs<'_>,
) -> (String, bool) {
    let mut policy = base_policy.to_owned();
    let mut stays: BTreeSet<String> = BTreeSet::new();
    for round in 1..=6 {
        let tag = format!("{name}-r{round}");
        eprintln!("\n######## PROBE {tag} policy={policy:?}");
        let res = match run_inline_case(&tag, r.clone(), &policy, files, &[], "verified", &[], obs)
        {
            Ok(r) => r,
            Err(e) => {
                eprintln!("  DRIVER ERR: {e}");
                return (format!("driver error round {round}: {e}"), false);
            }
        };
        dump(&tag, &res);
        let (none, names) = pins_of(&res.rendered_refusals);
        let terminal = res.rendered_refusals.is_empty() || none;
        let new: Vec<String> = names.into_iter().filter(|n| !stays.contains(n)).collect();
        if terminal || new.is_empty() {
            let ok = compile(&tag, &res, files, obs);
            let st = if res.rendered_refusals.is_empty() {
                "converged-clean".to_owned()
            } else if none {
                "stopped-pin-none".to_owned()
            } else {
                "STUCK-no-new-pins".to_owned()
            };
            let summary = format!(
                "RESULT {name}: {st} after {round} round(s); clang {}; last={:?}",
                if ok { "OK" } else { "FAIL" },
                res.rendered_refusals
            );
            eprintln!("{summary}");
            return (summary, ok);
        }
        for n in new {
            policy.push_str(&format!("stay {n}\n"));
            stays.insert(n);
        }
    }
    (format!("RESULT {name}: DID NOT TERMINATE in 6 rounds"), false)
}

fn lp(name: &str, files: &[(&str, &str)], policy: &str, obs: Obs<'_>) {
    pin_loop(name, rule(), policy, files, obs);
}

// ---------------------------------------------------------------- first review's probes

#[test]
fn zz_b_rerun_first_review() {
    let a = "inline namespace legacy {\ninline int f() { return 1; }\n}\nnamespace [[deprecated]] legacy {\ninline int g() { return 2; }\n}\n";
    pin_loop("p04b", MigrateRule::parse("legacy", "acme::v2").unwrap(), "", &[("a.cpp", a)], None);

    let ns = "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n";
    let a = "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\nEND_NS\nBEGIN_NS\ninline int m2() { return 2; }\nEND_NS\n";
    lp("p05", &[("ns.h", ns), ("a.cpp", a)], "", None);
    let a = "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\nEND_NS\nBEGIN_NS\ninline int s() { return 2; }\nEND_NS\n";
    lp("p05b", &[("ns.h", ns), ("a.cpp", a)], "stay legacy::s()\n", None);

    let a = "#include \"dep/n.h\"\nnamespace NSNAME {\ninline int m() { return 1; }\n}\n";
    lp("p06b", &[("dep/n.h", "#pragma once\n#define NSNAME legacy\n"), ("a.cpp", a)], "", None);
    let h = "#pragma once\n#define NSNAME legacy\n";
    let a = "#include \"n.h\"\nnamespace NSNAME {\ninline int m() { return 1; }\n}\n";
    let b = "#include \"n.h\"\nnamespace legacy {\ninline int s() { return 0; }\n}\nint ub() { return NSNAME::s(); }\n";
    lp("p06c", &[("n.h", h), ("a.cpp", a), ("b.cpp", b)], "stay legacy::s()\n", None);

    let x = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = "#include \"x.h\"\nint ua() { return 0; }\n";
    let b = "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::f(); }\n";
    lp("p08", &[("x.h", x), ("a.cpp", a), ("b.cpp", b)], "", None);

    let a = "namespace legacy {\nnamespace sub {\ninline int m() { return 1; }\n}\n#include \"close.h\"\nint after() { return 0; }\n";
    lp("p09c", &[("close.h", "}\n"), ("a.cpp", a)], "", None);

    let n = "#pragma once\n#define NSNAME legacy\n";
    let a = "#include \"dep/n.h\"\nnamespace NSNAME {\ninline int m() { return 1; }\n#ifdef NEVER\ninline int n() { return 2; }\n#endif\n}\n";
    lp("p11c", &[("dep/n.h", n), ("a.cpp", a)], "", None);

    let h = "#pragma once\n#include \"dep/n.h\"\nnamespace NSNAME {\n#ifdef A\ninline int s() { return 0; }\n#else\ninline int m() { return 1; }\n#endif\n}\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &[])];
    lp("p18", &[("dep/n.h", n), ("h.h", h), ("a.cpp", "#include \"h.h\"\n")], "stay legacy::s()\n", Some(obs));

    let a = "#define OPEN(N) namespace N {\nOPEN(legacy)\nnamespace sub {\ninline int m() { return 1; }\n}\n}\n";
    lp("p19", &[("a.cpp", a)], "", None);

    let h2 = "#pragma once\n#include \"dep/n.h\"\nnamespace NSNAME {\ninline int m() { return 1; }\n#ifdef A\ninline int s() { return 0; }\n#endif\n}\n";
    lp("p20c", &[("dep/n.h", n), ("h.h", h2), ("a.cpp", "#include \"h.h\"\n")], "", None);
}

// ---------------------------------------------------------------- W1 class

#[test]
fn zz_b_w1_class() {
    // Three views of one header: root, under `other`, and nested `legacy::legacy`.
    let x = "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = "#include \"x.h\"\nint ua() { return legacy::f(); }\n";
    let b = "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::f(); }\n";
    let c = "namespace legacy {\n#include \"x.h\"\n}\nint uc() { return legacy::legacy::f(); }\n";
    lp("w1-three-views", &[("x.h", x), ("a.cpp", a), ("b.cpp", b), ("c.cpp", c)], "", None);
    // Two of them only: root and nested legacy::legacy.
    lp("w1-root-and-self-nested", &[("x.h", x), ("a.cpp", a), ("c.cpp", c)], "", None);

    // Refusal raised only by a skipped group: the `other` view exists only under -DB.
    let b2 = "#ifdef B\nnamespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::f(); }\n#else\n#include \"x.h\"\n#endif\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("b.cpp", &["-DB"]), ("b.cpp", &[])];
    lp("w1-skipped-group-view", &[("x.h", x), ("a.cpp", a), ("b.cpp", b2)], "", Some(obs));
    // Same, but the -DB observer is the only reader of b.cpp.
    let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("b.cpp", &["-DB"])];
    lp("w1-skipped-group-view-only", &[("x.h", x), ("a.cpp", a), ("b.cpp", b2)], "", Some(obs));

    // A refusal at a nested opening: `sub.h`'s opening is read as legacy::sub and legacy::w::sub.
    let sub = "namespace sub {\ninline int f() { return 1; }\n}\n";
    let a = "namespace legacy {\n#include \"sub.h\"\n}\nint ua() { return legacy::sub::f(); }\n";
    let b = "namespace legacy {\nnamespace w {\n#include \"sub.h\"\n}\n}\nint ub() { return legacy::w::sub::f(); }\n";
    lp("w1-nested-two-views", &[("sub.h", sub), ("a.cpp", a), ("b.cpp", b)], "", None);
    // Nested opening read inside the root and outside the rule root.
    let b = "#include \"sub.h\"\nint ub() { return sub::f(); }\n";
    lp("w1-nested-inside-and-outside", &[("sub.h", sub), ("a.cpp", a), ("b.cpp", b)], "", None);
    // Nested opening with one stayer, read under two views.
    let sub2 = "namespace sub {\ninline int f() { return 1; }\ninline int s() { return 2; }\n}\n";
    let b = "namespace legacy {\nnamespace w {\n#include \"sub.h\"\n}\n}\nint ub() { return legacy::w::sub::f(); }\n";
    lp("w1-nested-two-views-stayer", &[("sub.h", sub2), ("a.cpp", a), ("b.cpp", b)], "stay legacy::sub::s()\n", None);

    // A header root read in two views with a keyless unit too: two block-level refusals at one site.
    let xk = "#pragma once\nnamespace legacy {\ntemplate <class T> requires ([] { return true; }()) int rf(T) { return 3; }\ninline int f() { return 1; }\n}\n";
    let a = "#include \"x.h\"\nint ua() { return legacy::f(); }\n";
    let b = "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::f(); }\n";
    lp("w1-two-refusals-one-site", &[("x.h", xk), ("a.cpp", a), ("b.cpp", b)], "", None);

    // Root in a header read in two views, one through an owned BEGIN macro.
    let ns = "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n";
    let xm = "#pragma once\n#include \"ns.h\"\nBEGIN_NS\ninline int f() { return 1; }\nEND_NS\n";
    let a = "#include \"x.h\"\nint ua() { return legacy::f(); }\n";
    let b = "#include \"ns.h\"\nnamespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::f(); }\n";
    lp("w1-owned-macro-two-views", &[("ns.h", ns), ("x.h", xm), ("a.cpp", a), ("b.cpp", b)], "", None);
}

// ---------------------------------------------------------------- W2 class

fn multi() -> MigrateRule {
    MigrateRule::parse("legacy", "acme::v2").unwrap()
}

#[test]
fn zz_b_w2_class() {
    let r = multi;
    // `namespace legacy::inline b`: valid as `acme::v2::inline b`.
    let a = "namespace legacy::inline b {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n";
    pin_loop("w2-nested-inline-b", r(), "", &[("a.cpp", a)], None);
    // Unknown vendor attribute.
    let a = "namespace [[x]] legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-attr-x", r(), "", &[("a.cpp", a)], None);
    // GNU attribute after the name.
    let a = "namespace legacy __attribute__((visibility(\"default\"))) {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-gnu-after", r(), "", &[("a.cpp", a)], None);
    // Digraph attribute.
    let a = "namespace <:<:deprecated:>:> legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-digraph-attr", r(), "", &[("a.cpp", a)], None);
    // Attribute via a macro (owned), and inline via a macro.
    let a = "#define ATTR [[deprecated]]\nnamespace ATTR legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-attr-macro", r(), "", &[("a.cpp", a)], None);
    let a = "#define ATTR __attribute__((visibility(\"default\")))\nnamespace legacy ATTR {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-gnu-attr-macro-after", r(), "", &[("a.cpp", a)], None);
    let a = "#define INL inline\nINL namespace legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-inline-macro", r(), "", &[("a.cpp", a)], None);
    // Attribute present only in one configuration (macro).
    let a = "#ifdef X\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\nnamespace ATTR legacy {\ninline int f() { return 1; }\n}\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DX"]), ("a.cpp", &[])];
    pin_loop("w2-attr-one-config", r(), "", &[("a.cpp", a)], Some(obs));
    // Macro-written name (owned #define), inline opening.
    let a = "#define NSNAME legacy\ninline namespace NSNAME {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-define-name-inline", r(), "", &[("a.cpp", a)], None);
    let a = "#define NSNAME legacy\nnamespace NSNAME {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-define-name-plain", r(), "", &[("a.cpp", a)], None);
    // Owned BEGIN macro with inline.
    let ns = "#pragma once\n#define BEGIN_NS inline namespace legacy {\n#define END_NS }\n";
    let a = "#include \"ns.h\"\nBEGIN_NS\ninline int f() { return 1; }\nEND_NS\n";
    pin_loop("w2-begin-macro-inline", r(), "", &[("ns.h", ns), ("a.cpp", a)], None);
    // Owned BEGIN macro with attribute.
    let ns = "#pragma once\n#define BEGIN_NS namespace [[deprecated]] legacy {\n#define END_NS }\n";
    pin_loop("w2-begin-macro-attr", r(), "", &[("ns.h", ns), ("a.cpp", a)], None);
    // Opening split across lines with a comment and with line splices.
    let a = "inline /* c */\nnamespace\n// x\nlegacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-split-comment-inline", r(), "", &[("a.cpp", a)], None);
    let a = "namespace /* [[ */ [\\\n[deprecated]]\nlegacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-splice-attr", r(), "", &[("a.cpp", a)], None);
    let a = "inl\\\nine namespace legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-splice-inline-kw", r(), "", &[("a.cpp", a)], None);
    let a = "namespace leg\\\nacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-splice-in-name-single", rule(), "", &[("a.cpp", a)], None);
    pin_loop("w2-splice-in-name-multi", r(), "", &[("a.cpp", a)], None);
    // A comment that looks like an attribute: must NOT refuse.
    let a = "namespace /* [[deprecated]] */ legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-comment-attr-not-refused", r(), "", &[("a.cpp", a)], None);
    // Three and four components.
    let a = "namespace legacy {\ninline int f() { return 1; }\n}\nnamespace legacy::d {\ninline int g() { return 2; }\n}\n";
    pin_loop("w2-three", MigrateRule::parse("legacy", "a::b::c").unwrap(), "", &[("a.cpp", a)], None);
    pin_loop("w2-four", MigrateRule::parse("legacy", "a::b::c::d").unwrap(), "", &[("a.cpp", a)], None);
    let a = "inline namespace legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-three-inline", MigrateRule::parse("legacy", "a::b::c").unwrap(), "", &[("a.cpp", a)], None);
    // Multi-component from with inline in nested form.
    let a = "namespace outer {\ninline namespace legacy {\ninline int f() { return 1; }\n}\n}\n";
    pin_loop("w2-outer-inline", MigrateRule::parse("outer::legacy", "outer::acme::v2").unwrap(), "", &[("a.cpp", a)], None);
    // `--to` that names an existing namespace.
    let a = "namespace acme {\ninline int other() { return 0; }\n}\nnamespace legacy {\ninline int f() { return 1; }\n}\nint u() { return acme::other(); }\n";
    pin_loop("w2-to-existing", rule(), "", &[("a.cpp", a)], None);
    let a = "namespace acme {\nint x;\n}\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-to-existing-noninline-root-inline", rule(), "", &[("a.cpp", a)], None);
    let a = "namespace acme {\nnamespace v2 {\nint x;\n}\n}\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-to-existing-multi", multi(), "", &[("a.cpp", a)], None);
    let a = "struct acme {};\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-to-existing-class", rule(), "", &[("a.cpp", a)], None);
    let a = "namespace acme {\nstruct v2 {};\n}\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-to-existing-class-component", multi(), "", &[("a.cpp", a)], None);
    let a = "namespace acme {\ninline int f() { return 0; }\n}\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w2-to-existing-collision", rule(), "", &[("a.cpp", a)], None);
}

// ---------------------------------------------------------------- W3 class

#[test]
fn zz_b_w3_class() {
    // Open in main, close in header; movers only nested; then the other order.
    let a = "namespace legacy {\nnamespace sub {\ninline int m() { return 1; }\n}\n#include \"close.h\"\n";
    lp("w3-open-main-nested", &[("close.h", "}\n"), ("a.cpp", a)], "", None);
    let a = "#include \"open.h\"\nnamespace sub {\ninline int m() { return 1; }\n}\n}\n";
    lp("w3-open-header-nested", &[("open.h", "namespace legacy {\n"), ("a.cpp", a)], "", None);
    // Empty root, both orders.
    let a = "namespace legacy {\n#include \"close.h\"\nint g() { return 0; }\n";
    lp("w3-empty-root-close-hdr", &[("close.h", "}\n"), ("a.cpp", a)], "", None);
    let a = "#include \"open.h\"\n}\nint g() { return 0; }\n";
    lp("w3-empty-root-open-hdr", &[("open.h", "namespace legacy {\n"), ("a.cpp", a)], "", None);
    // Nested only, root opened by header, close in another header (begin/end).
    let a = "#include \"open.h\"\nnamespace sub {\ninline int m() { return 1; }\n}\n#include \"close.h\"\n";
    lp("w3-begin-end-headers-nested", &[("open.h", "namespace legacy {\n"), ("close.h", "}\n"), ("a.cpp", a)], "", None);
    // A header root closed in another header, read by two TUs.
    let h = "#pragma once\nnamespace legacy {\nnamespace sub {\ninline int m() { return 1; }\n}\n#include \"close.h\"\n";
    lp("w3-header-root-two-tus", &[("h.h", h), ("close.h", "}\n"), ("a.cpp", "#include \"h.h\"\n"), ("b.cpp", "#include \"h.h\"\nint ub() { return legacy::sub::m(); }\n")], "", None);
    // Mixed nested stays, root split.
    let a = "namespace legacy {\nnamespace sub {\ninline int m() { return 1; }\n}\nnamespace st {\ninline int s() { return 1; }\n}\n#include \"close.h\"\n";
    lp("w3-open-main-nested-stayer", &[("close.h", "}\n"), ("a.cpp", a)], "stay legacy::st::s()\n", None);
    // The close comes from a macro defined in another file.
    let a = "#include \"end.h\"\nnamespace legacy {\nnamespace sub {\ninline int m() { return 1; }\n}\nEND_NS\n";
    lp("w3-close-macro", &[("end.h", "#define END_NS }\n"), ("a.cpp", a)], "", None);
}

// ---------------------------------------------------------------- W4 / pin loops on every kind

#[test]
fn zz_b_w4_loops() {
    // include_split: p08 shape with two movers and nested.
    let x = "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\nnamespace sub {\ninline int g() { return 2; }\n}\n}\n";
    let a = "#include \"x.h\"\nint ua() { return legacy::f() + legacy::sub::g(); }\n";
    let b = "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::f(); }\n";
    lp("w4-include-split", &[("x.h", x), ("a.cpp", a), ("b.cpp", b)], "", None);
    // include_split at member level (mixed include), the block itself renamed (wraps are 194's).
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "namespace legacy {\n#include \"inc.h\"\ninline int k() { return 2; }\n}\n";
    lp("w4-member-include-split", &[("inc.h", inc), ("a.cpp", a)], "stay legacy::s()\n", None);
    // macro_body: read-only BEGIN macro, two observers with different movers.
    let ns = "#pragma once\n#define DEP_BEGIN_NS namespace legacy {\n#define DEP_END_NS }\n";
    let h = "#pragma once\n#include \"dep/ns.h\"\nDEP_BEGIN_NS\n#ifdef A\ninline int m1() { return 1; }\n#else\ninline int m2() { return 2; }\n#endif\nDEP_END_NS\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &[])];
    lp("w4-macro-body-readonly-begin", &[("dep/ns.h", ns), ("h.h", h), ("a.cpp", "#include \"h.h\"\n")], "", Some(obs));
    // macro_body: read-only NSNAME with a nested mover only seen in one config and an unobserved group.
    let n = "#pragma once\n#define NSNAME legacy\n";
    let h = "#pragma once\n#include \"dep/n.h\"\nnamespace NSNAME {\n#ifdef A\nnamespace sub {\ninline int m() { return 1; }\n}\n#endif\n#ifdef NEVER\ninline int z() { return 3; }\n#endif\ninline int s() { return 0; }\n}\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &[])];
    lp("w4-macro-body-nsname-nested", &[("dep/n.h", n), ("h.h", h), ("a.cpp", "#include \"h.h\"\n")], "stay legacy::s()\n", Some(obs));
    // macro_body via the fold (owned macro braces, Mixed): BEGIN macro owned with stayer in same block.
    let ns = "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n";
    let a = "#include \"ns.h\"\nBEGIN_NS\ninline int m() { return 1; }\ninline int s() { return 2; }\nEND_NS\n";
    lp("w4-macro-body-owned-mixed", &[("ns.h", ns), ("a.cpp", a)], "stay legacy::s()\n", None);
    // crossing (tier 1 name), mover only in one config.
    let a = "#define OPEN(N) namespace N {\nOPEN(legacy)\n#ifdef A\ninline int m() { return 1; }\n#endif\ninline int s() { return 0; }\n}\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &[])];
    lp("w4-crossing-one-config", &[("a.cpp", a)], "stay legacy::s()\n", Some(obs));
    // unkeyed_unit (WP-175 FR10): keyless template beside a keyed mover; also alone; also nested.
    let rf = "template <class T> requires ([] { return true; }()) int rf(T) { return 3; }\n";
    let x = format!("#pragma once\nnamespace legacy {{\n{rf}struct K {{ int v; }};\ninline int g() {{ return 1; }}\n}}\n");
    let m = "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 && legacy::K{}.v == 0 ? 0 : 1; }\n";
    lp("w4-unkeyed", &[("x.h", &x), ("m.cpp", m)], "", None);
    let x2 = format!("#pragma once\nnamespace legacy {{\n{rf}}}\n");
    let m2 = "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 ? 0 : 1; }\n";
    lp("w4-unkeyed-alone", &[("x.h", &x2), ("m.cpp", m2)], "", None);
    let x3 = format!("#pragma once\nnamespace legacy {{\nnamespace in {{\n{rf}}}\ninline int g() {{ return 1; }}\n}}\n");
    let m3 = "#include \"x.h\"\nint main() { return legacy::in::rf(0) == 3 && legacy::g() ? 0 : 1; }\n";
    lp("w4-unkeyed-nested", &[("x.h", &x3), ("m.cpp", m3)], "", None);
    // unkeyed in a root read by two TUs, one also having its own reopening.
    let d = "#include \"x.h\"\nnamespace legacy {\nint h() { return 0; }\n}\n";
    lp("w4-unkeyed-two-tus", &[("x.h", &x), ("m.cpp", m), ("d.cpp", d)], "", None);
    // unkeyed only in one configuration.
    let x4 = format!("#pragma once\nnamespace legacy {{\n#ifdef A\n{rf}#endif\ninline int g() {{ return 1; }}\n}}\n");
    let obs: &[(&str, &[&str])] = &[("m.cpp", &["-DA"]), ("m.cpp", &[])];
    let m4 = "#include \"x.h\"\nint main() { return legacy::g(); }\n";
    lp("w4-unkeyed-one-config", &[("x.h", &x4), ("m.cpp", m4)], "", Some(obs));
    // unkeyed + read-only name macro.
    let x5 = format!("#pragma once\n#include \"dep/n.h\"\nnamespace NSNAME {{\n{rf}inline int g() {{ return 1; }}\n}}\n");
    lp("w4-unkeyed-readonly-name", &[("dep/n.h", n), ("x.h", &x5), ("m.cpp", m4)], "", None);
    // contested: owned BEGIN_NS, a mover block and a stayer block.
    let a = "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\nEND_NS\nBEGIN_NS\ninline int s() { return 2; }\nEND_NS\n";
    lp("w4-contested", &[("ns.h", ns), ("a.cpp", a)], "stay legacy::s()\n", None);
    // contested across TUs: owned BEGIN_NS used by two TUs, one all-stayer.
    let a = "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\nEND_NS\n";
    let b = "#include \"ns.h\"\nBEGIN_NS\ninline int s() { return 2; }\nEND_NS\n";
    lp("w4-contested-two-tus", &[("ns.h", ns), ("a.cpp", a), ("b.cpp", b)], "stay legacy::s()\n", None);
    // nested_opening: inline root with multi-component to; and with a refusal from the basis too.
    let a = "inline namespace legacy {\ninline int f() { return 1; }\n}\n";
    pin_loop("w4-nested-opening", multi(), "", &[("a.cpp", a)], None);
    let x = "#pragma once\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = "#include \"x.h\"\n";
    let b = "namespace other {\n#include \"x.h\"\n}\n";
    pin_loop("w4-nested-opening-plus-include-split", multi(), "", &[("x.h", x), ("a.cpp", a), ("b.cpp", b)], None);
    // nested_opening at one opening + a curable refusal in another file: does the run stop early?
    let y = "#pragma once\nnamespace legacy {\ninline int g() { return 1; }\n}\n";
    let c = "namespace other {\n#include \"y.h\"\n}\n";
    let a2 = "inline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let b2 = "#include \"y.h\"\n";
    pin_loop("w4-nested-opening-and-other-refusal", multi(), "", &[("y.h", y), ("a.cpp", a2), ("b.cpp", b2), ("c.cpp", c)], None);
    // The inline root's pin is rendered without the inline namespace; stay by the qualified name.
    pin_loop("w4-nested-opening-plus-include-split-qualified", multi(), "stay legacy::f()\n", &[("x.h", x), ("a.cpp", a), ("b.cpp", b)], None);
}

#[test]
fn zz_b_w2_inline_mismatch_root() {
    // Reverse: non-inline root moved into a destination declared inline in a dependency.
    let dep = "#pragma once\ninline namespace acme {\nint x;\n}\n";
    let a = "#include \"dep/acme.h\"\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    lp("w2-reverse-inline-mismatch-root", &[("dep/acme.h", dep), ("a.cpp", a)], "", None);
    // Forward, the destination in a dependency.
    let dep = "#pragma once\nnamespace acme {\nint x;\n}\n";
    let a = "#include \"dep/acme.h\"\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    lp("w2-forward-inline-mismatch-root-dep", &[("dep/acme.h", dep), ("a.cpp", a)], "", None);
}

// ---------------------------------------------------------------- SF4 absorption at one site

#[test]
fn zz_b_sf4_absorb_one_site() {
    let a = "#ifdef X\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\n#define OPEN(N) namespace ATTR N {\nOPEN(legacy)\n#ifdef Y1\ninline int m() { return 1; }\n#endif\n#ifdef Y2\ninline int n() { return 2; }\n#endif\ninline int k() { return 3; }\n}\n";
    let orders: [&[(&str, &[&str])]; 3] = [
        &[("a.cpp", &["-DX"]), ("a.cpp", &["-DY1"]), ("a.cpp", &["-DY2"])],
        &[("a.cpp", &["-DY1"]), ("a.cpp", &["-DX"]), ("a.cpp", &["-DY2"])],
        &[("a.cpp", &["-DY1"]), ("a.cpp", &["-DY2"]), ("a.cpp", &["-DX"])],
    ];
    for (i, o) in orders.iter().enumerate() {
        pin_loop(&format!("sf4-absorb-order{i}"), multi(), "", &[("a.cpp", a)], Some(o));
    }
    // Without the X observer: curable.
    let o: &[(&str, &[&str])] = &[("a.cpp", &["-DY1"]), ("a.cpp", &["-DY2"])];
    pin_loop("sf4-no-x", multi(), "", &[("a.cpp", a)], Some(o));
    // X alone, then with the movers pinned: does staying the movers cure nested_opening?
    let o: &[(&str, &[&str])] = &[("a.cpp", &["-DX"])];
    pin_loop("sf4-x-alone-pinned", multi(), "stay legacy::k()\n", &[("a.cpp", a)], Some(o));
}

// ---------------------------------------------------------------- W4 keep: local movers vs fold movers

#[test]
fn zz_b_w4_local_vs_fold_movers() {
    let n = "#pragma once\n#define NSNAME legacy\n";
    let cases: &[(&str, &str)] = &[
        ("static-fn", "static int sf() { return 1; }\n"),
        ("unnamed-ns", "namespace {\nint uf() { return 2; }\n}\n"),
        ("alias", "using T = int;\n"),
        ("enum", "enum E { e0 };\n"),
        ("static-assert", "static_assert(true);\n"),
        ("extern-c", "extern \"C\" int c_fn();\n"),
        ("var-template", "template <class T> constexpr int vt = 1;\n"),
        ("friend-only", "struct C;\nstruct D { friend int g(D) { return 1; } };\n"),
        ("concept", "template <class T> concept Cn = true;\n"),
        ("deduction-guide", "template <class T> struct W { W(T) {} };\nW(int) -> W<int>;\n"),
    ];
    for (tag, body) in cases {
        let a = format!("#include \"dep/n.h\"\nnamespace NSNAME {{\n{body}}}\nint use_it() {{ return 0; }}\n");
        lp(&format!("w4lv-ro-{tag}"), &[("dep/n.h", n), ("a.cpp", &a)], "", None);
        // Owned-name baseline: what moves.
        let b = format!("namespace legacy {{\n{body}}}\nint use_it() {{ return 0; }}\n");
        lp(&format!("w4lv-owned-{tag}"), &[("a.cpp", &b)], "", None);
    }
}
