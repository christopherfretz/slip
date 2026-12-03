//! Review 252 probes (not for landing as is): the bug class "a stayer that moves
//! silently because nothing checked that the plan honours it", under the production
//! `Unwired` pin loop. Each case prints the loop's end, its refusals and its image,
//! and compiles the image with clang++-19.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::migrate_driver::{CaseResult, run_inline_case};
use slip_kiln::tree::Tree;
use slip_model::migrate::MigrateRule;

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

type Obs<'a> = Option<&'a [(&'a str, &'a [&'a str])]>;

#[derive(Debug)]
#[allow(dead_code)]
struct Loop {
    end: String,
    rounds: usize,
    policy: String,
    refusals: Vec<BTreeSet<String>>,
    last: Option<CaseResult>,
}

fn split_pins(list: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let b = list.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if list[i..].starts_with("operator") {
            i += "operator".len();
            while i < b.len() && b"<>=!+-*/%^&|~".contains(&b[i]) {
                i += 1;
            }
            continue;
        }
        match b[i] {
            b'(' | b'<' => depth += 1,
            b')' | b'>' => depth -= 1,
            b',' if depth == 0 && b.get(i + 1) == Some(&b' ') => {
                out.push(list[start..i].to_owned());
                start = i + 2;
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(list[start..].to_owned());
    out
}

fn pin_loop(name: &str, base: &str, files: &[(&str, &str)], obs: Obs<'_>) -> Loop {
    let mut policy = base.to_owned();
    let mut stays: BTreeSet<String> = BTreeSet::new();
    let mut refusals = Vec::new();
    for round in 1..=6 {
        let tag = format!("{name}-r{round}");
        let res = match run_inline_case(&tag, rule(), &policy, files, &[], "verified", &[], obs) {
            Ok(r) => r,
            Err(e) => {
                return Loop { end: format!("PlanError({e})"), rounds: round, policy, refusals, last: None };
            }
        };
        if let Some(e) = &res.fold_error {
            return Loop {
                end: format!("FoldError({e})"),
                rounds: round,
                policy,
                refusals,
                last: Some(res),
            };
        }
        refusals.push(res.rendered_refusals.clone());
        let mut none = false;
        let mut names = Vec::new();
        for l in &res.rendered_refusals {
            let Some(idx) = l.find(" pin ") else { continue };
            let tail = &l[idx + 5..];
            if tail == "none" {
                none = true;
            } else {
                names.extend(split_pins(tail));
            }
        }
        let new: BTreeSet<String> = names.into_iter().filter(|n| !stays.contains(n)).collect();
        let end = if res.rendered_refusals.is_empty() {
            Some("Converged")
        } else if none {
            Some("PinNone")
        } else if new.is_empty() {
            Some("Stuck")
        } else {
            None
        };
        if let Some(end) = end {
            return Loop { end: end.to_owned(), rounds: round, policy, refusals, last: Some(res) };
        }
        for n in new {
            policy.push_str(&format!("stay {n}\n"));
            stays.insert(n);
        }
    }
    panic!("{name}: no end in 6 rounds: {refusals:?}");
}

fn compile(tag: &str, post: &BTreeMap<String, Vec<u8>>, obs: Obs<'_>) -> Result<(), String> {
    let pairs: Vec<(&str, &[u8])> = post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&common::work_root(), &format!("{tag}-cxx"), &pairs).unwrap();
    let root = tree.root();
    common::migrate_driver::dirlinks(root, post);
    let tus: Vec<(String, Vec<String>)> = match obs {
        Some(o) => o
            .iter()
            .map(|(t, f)| ((*t).to_owned(), f.iter().map(|s| (*s).to_owned()).collect()))
            .collect(),
        None => post
            .keys()
            .filter(|k| k.ends_with(".cpp") && !k.starts_with("dep/"))
            .map(|k| (k.clone(), Vec::new()))
            .collect(),
    };
    for (tu, flags) in tus {
        let out = std::process::Command::new("clang++-19")
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(format!("-I{}", root.display()))
            .args(&flags)
            .arg(root.join(&tu))
            .current_dir(root)
            .output()
            .map_err(|e| format!("{tag}: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "clang rejected {tu} {flags:?}:\n{}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }
    Ok(())
}

/// Runs the loop and reports. Returns (end, compiled-ok).
fn report(name: &str, policy: &str, files: &[(&str, &str)], obs: Obs<'_>) -> (Loop, Result<(), String>) {
    // The pre-image must compile, or the probe is wrong.
    let pre: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(k, v)| ((*k).to_owned(), v.as_bytes().to_vec())).collect();
    compile(&format!("{name}-pre"), &pre, obs).unwrap_or_else(|e| panic!("{name}: pre-image: {e}"));
    let lp = pin_loop(name, policy, files, obs);
    let mut s = format!("=== {name}: end {} rounds {} policy {:?}\n", lp.end, lp.rounds, lp.policy);
    for (i, r) in lp.refusals.iter().enumerate() {
        s.push_str(&format!("  round {}: {:?}\n", i + 1, r));
    }
    let cr = if let Some(last) = &lp.last {
        if let Some(e) = &last.fold_error {
            s.push_str(&format!("  fold error: {e}\n"));
        }
        for (f, text) in &last.actual_post {
            let pre = files.iter().find(|(k, _)| k == f).map(|(_, v)| *v).unwrap_or("");
            if text.as_slice() != pre.as_bytes() {
                s.push_str(&format!("  --- {f} (edited)\n{}\n", String::from_utf8_lossy(text)));
            }
        }
        let c = compile(name, &last.actual_post, obs);
        s.push_str(&format!("  image: {}\n", match &c { Ok(()) => "compiles".to_owned(), Err(e) => e.clone() }));
        c
    } else {
        Err("no image".to_owned())
    };
    eprintln!("{s}");
    (lp, cr)
}

fn dep_use(e: &str) -> String {
    format!("#pragma once\ninline int use_dep() {{ return {e}; }}\n")
}

const TAIL: &str = "#include \"dep/u.h\"\nint ua() { return use_dep(); }\n";

#[test]
fn zz252_p1_macro_written_nested_opening_holds_stayer() {
    let u = dep_use("legacy::sub::s()");
    let a = format!(
        "#define SUB namespace sub {{ inline int s() {{ return 0; }} }}\n\
         namespace legacy {{\nSUB\ninline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let (lp, c) = report("p1", "stay legacy::sub::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], None);
    let _ = (lp, c);
}

#[test]
fn zz252_p1b_macro_written_nested_opening_braces() {
    let u = dep_use("legacy::sub::s()");
    let a = format!(
        "#define BEGIN_SUB namespace sub {{\n#define END_SUB }}\n\
         namespace legacy {{\nBEGIN_SUB\ninline int s() {{ return 0; }}\nEND_SUB\ninline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p1b", "stay legacy::sub::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], None);
}

#[test]
fn zz252_p2_inline_namespace_stayer() {
    let u = dep_use("legacy::v1::s() + legacy::s()");
    let a = format!(
        "namespace legacy {{\ninline namespace v1 {{\ninline int s() {{ return 0; }}\n}}\ninline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p2", "stay legacy::v1::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], None);
    // The stayer outside, the mover inside the inline namespace.
    let u = dep_use("legacy::s()");
    let a = format!(
        "namespace legacy {{\ninline namespace v1 {{\ninline int k() {{ return 2; }}\n}}\ninline int s() {{ return 0; }}\n}}\n{TAIL}"
    );
    let _ = report("p2b", "stay legacy::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], None);
}

#[test]
fn zz252_p3_extern_c_block_stayer() {
    let u = dep_use("legacy::s()");
    let a = format!(
        "namespace legacy {{\nextern \"C\" {{\ninline int s() {{ return 0; }}\n}}\ninline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p3", "stay legacy::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], None);
    // `extern "C++"` two deep, in a nested opening inside a linkage block.
    let u = dep_use("legacy::sub::s()");
    let a = format!(
        "namespace legacy {{\nextern \"C++\" {{\nnamespace sub {{\nextern \"C++\" {{\ninline int s() {{ return 0; }}\n}}\n}}\n}}\ninline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p3b", "stay legacy::sub::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], None);
}

#[test]
fn zz252_p4_using_declaration_member() {
    // A using-declaration inside the owned root, named by a dependency through the root.
    let o = "#pragma once\nnamespace other {\ninline int f() { return 1; }\n}\n";
    let u = dep_use("legacy::f()");
    let a = format!(
        "#include \"dep/o.h\"\nnamespace legacy {{\nusing other::f;\ninline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p4", "", &[("dep/o.h", o), ("dep/u.h", &u), ("a.cpp", &a)], None);
}

#[test]
fn zz252_p5_explicit_specialization_of_dependency_template() {
    let p = "#pragma once\nnamespace legacy {\ntemplate <class T> struct P { static int v() { return 0; } };\n\
             template <class T> int fv(T) { return 0; }\n}\n";
    let u = dep_use("legacy::P<int>::v() + legacy::fv(1)");
    let a = format!(
        "#include \"dep/p.h\"\nnamespace legacy {{\ntemplate <> struct P<int> {{ static int v() {{ return 1; }} }};\n\
         inline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p5-class", "", &[("dep/p.h", p), ("dep/u.h", &u), ("a.cpp", &a)], None);
    let a = format!(
        "#include \"dep/p.h\"\nnamespace legacy {{\ntemplate <> inline int fv<int>(int) {{ return 1; }}\n\
         inline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p5-fn", "", &[("dep/p.h", p), ("dep/u.h", &u), ("a.cpp", &a)], None);
    // A partial specialization.
    let a = format!(
        "#include \"dep/p.h\"\nnamespace legacy {{\ntemplate <class T> struct P<T *> {{ static int v() {{ return 2; }} }};\n\
         inline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p5-partial", "", &[("dep/p.h", p), ("dep/u.h", &u), ("a.cpp", &a)], None);
}

#[test]
fn zz252_p6_out_of_line_member_of_dependency_class() {
    let d = "#pragma once\nnamespace legacy {\nstruct D { int f() const; static int n; };\n}\n";
    let u = dep_use("legacy::D{}.f() + legacy::D::n");
    let a = format!(
        "#include \"dep/d.h\"\nnamespace legacy {{\nint D::f() const {{ return 1; }}\nint D::n = 3;\n\
         inline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p6", "", &[("dep/d.h", d), ("dep/u.h", &u), ("a.cpp", &a)], None);
    // Definition of a dependency's declared function, in the owned root.
    let d = "#pragma once\nnamespace legacy {\nint g();\n}\n";
    let u = dep_use("legacy::g()");
    let a = format!(
        "#include \"dep/d.h\"\nnamespace legacy {{\nint g() {{ return 1; }}\ninline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p6b", "", &[("dep/d.h", d), ("dep/u.h", &u), ("a.cpp", &a)], None);
}

#[test]
fn zz252_p7_opening_in_one_header_closed_in_the_tu() {
    let begin = "namespace legacy {\n";
    let u = dep_use("legacy::s()");
    let a = format!("#include \"begin.h\"\ninline int s() {{ return 0; }}\ninline int k() {{ return 2; }}\n}}\n{TAIL}");
    let b = "#include \"begin.h\"\ninline int m() { return 3; }\n}\n";
    let _ = report(
        "p7",
        "stay legacy::s()\n",
        &[("begin.h", begin), ("dep/u.h", &u), ("a.cpp", &a), ("b.cpp", b)],
        None,
    );
}

#[test]
fn zz252_p8_observers_disagree_on_the_stayer() {
    // Under -DA `s` is in a nested opening; without, it is a direct member. The stayer is
    // seen by one observer only, and the other observer's view has only movers.
    let u = dep_use("legacy::s()");
    let a = format!(
        "namespace legacy {{\n#ifdef A\ninline int s() {{ return 0; }}\n#else\ninline int m() {{ return 1; }}\n#endif\n\
         inline int k() {{ return 2; }}\n}}\n#ifdef A\n{TAIL}#endif\n"
    );
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &["-DA"]), ("a.cpp", &[])];
    let _ = report("p8", "stay legacy::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], Some(&obs));
    // The stayer in a header read by one observer only, under the root of a header
    // both read.
    let h = "#pragma once\nnamespace legacy {\n#ifdef A\n#include \"inc.h\"\n#endif\ninline int k() { return 2; }\n}\n";
    let inc = "inline int s() { return 0; }\n";
    let a = format!("#include \"h.h\"\n#ifdef A\n{TAIL}#endif\n");
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &["-DA"]), ("a.cpp", &[])];
    let _ = report(
        "p8b",
        "stay legacy::s()\n",
        &[("h.h", h), ("inc.h", inc), ("dep/u.h", &u), ("a.cpp", &a)],
        Some(&obs),
    );
}

#[test]
fn zz252_p9_reopened_root_across_headers_member_level() {
    // h2.h reopens `legacy` and is included by h1.h at member level of h1's root:
    // `legacy::legacy`. The stayer is in h2's text.
    let h1 = "#pragma once\nnamespace legacy {\ninline int k() { return 2; }\n}\n";
    let h2 = "#pragma once\n#include \"h1.h\"\nnamespace legacy {\ninline int s() { return 0; }\n}\n";
    let u = dep_use("legacy::s() + legacy::k()");
    let a = format!("#include \"h2.h\"\n{TAIL}");
    let _ = report("p9", "stay legacy::s()\n", &[("h1.h", h1), ("h2.h", h2), ("dep/u.h", &u), ("a.cpp", &a)], None);
}

#[test]
fn zz252_p10_export_block() {
    // `export { }` outside a module interface is ill-formed: try the shape anyway (the
    // pre-image compile tells).
    let u = dep_use("legacy::s()");
    let a = format!(
        "export module m;\nexport namespace legacy {{\ninline int s() {{ return 0; }}\ninline int k() {{ return 2; }}\n}}\n"
    );
    let pre: BTreeMap<String, Vec<u8>> =
        [("dep/u.h".to_owned(), u.as_bytes().to_vec()), ("a.cpp".to_owned(), a.as_bytes().to_vec())].into();
    eprintln!("p10 pre: {:?}", compile("p10-pre", &pre, None));
    let lp = pin_loop("p10", "stay legacy::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], None);
    eprintln!("p10: {} {:?}", lp.end, lp.refusals);
}

#[test]
fn zz252_p11_nested_header_read_under_root_and_outside_from() {
    let sub = "namespace sub {\ninline int f() { return 1; }\ninline int s() { return 2; }\n}\n";
    let u = dep_use("legacy::sub::s()");
    let a = format!("namespace legacy {{\n#include \"sub.h\"\n}}\n#include \"dep/u.h\"\nint ua() {{ return legacy::sub::f() + use_dep(); }}\n");
    let b = "namespace other {\n#include \"sub.h\"\n}\nint ub() { return other::sub::f() + other::sub::s(); }\n";
    let _ = report(
        "p11",
        "stay legacy::sub::s()\n",
        &[("sub.h", sub), ("dep/u.h", &u), ("a.cpp", &a), ("b.cpp", b)],
        None,
    );
    // No stay: the shared header's opening is read under `legacy` and under `other`.
    let _ = report("p11b", "", &[("sub.h", sub), ("a.cpp", &a.replace("#include \"dep/u.h\"\n", "").replace(" + use_dep()", "")), ("b.cpp", b)], None);
}

#[test]
fn zz252_p12_dskip_unread_group_mover_used_by_dependency_config() {
    // The `09` §5.2 hazard D-skip accepts: a mover in a group no observer reads.
    let a = "namespace legacy {\ninline int s() { return 0; }\n#ifdef NEVER\ninline int hidden() { return 1; }\n#endif\n}\n";
    let _ = report("p12", "stay legacy::s()\n", &[("a.cpp", a)], None);
}

#[test]
fn zz252_p13_two_level_include_chain() {
    let leaf = "inline int s() { return 0; }\n";
    let u = dep_use("legacy::mid::s()");
    let mid = "namespace mid {\n#include \"leaf.h\"\n}\n";
    let a = format!("namespace legacy {{\n#include \"mid.h\"\ninline int k() {{ return 2; }}\n}}\n{TAIL}");
    let _ = report("p13", "stay legacy::mid::s()\n", &[("leaf.h", leaf), ("mid.h", mid), ("dep/u.h", &u), ("a.cpp", &a)], None);
    // The chain with no opening in the middle.
    let u = dep_use("legacy::sub::s()");
    let leaf = "namespace sub {\ninline int s() { return 0; }\n}\n";
    let mid = "#include \"leaf.h\"\n";
    let _ = report("p13b", "stay legacy::sub::s()\n", &[("leaf.h", leaf), ("mid.h", mid), ("dep/u.h", &u), ("a.cpp", &a)], None);
    // The stayer's header is included at member level and ALSO at file scope by another
    // TU (its own opening a root there).
    let leaf = "#pragma once\nnamespace legacy {\ninline int s() { return 0; }\n}\n";
    let u = dep_use("legacy::s()");
    let a = format!("namespace outer {{\n#include \"leaf.h\"\n}}\nnamespace legacy {{\ninline int k() {{ return 2; }}\n}}\n");
    let b = format!("#include \"leaf.h\"\n{TAIL}");
    let _ = report("p13c", "stay legacy::s()\n", &[("leaf.h", leaf), ("dep/u.h", &u), ("a.cpp", &a), ("b.cpp", &b)], None);
}

#[test]
fn zz252_p14_every_mover_in_a_group_one_observer_reads() {
    let u = dep_use("legacy::s()");
    let a = format!("namespace legacy {{\ninline int s() {{ return 0; }}\n#ifdef A\ninline int m() {{ return 1; }}\n#endif\n}}\n{TAIL}");
    for (i, obs) in [
        [("a.cpp", &["-DA"][..]), ("a.cpp", &[][..])],
        [("a.cpp", &[][..]), ("a.cpp", &["-DA"][..])],
    ]
    .iter()
    .enumerate()
    {
        let _ = report(&format!("p14-{i}"), "stay legacy::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], Some(&obs[..]));
    }
    // Only the observer that does not read the group: D-skip keeps the block whole.
    let obs: [(&str, &[&str]); 1] = [("a.cpp", &[])];
    let _ = report("p14-none", "stay legacy::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], Some(&obs));
}

#[test]
fn zz252_p15_reruns() {
    // p2 with the inline namespace's entity named without its segment.
    let u = dep_use("legacy::v1::s() + legacy::s()");
    let a = format!(
        "namespace legacy {{\ninline namespace v1 {{\ninline int s() {{ return 0; }}\n}}\ninline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p2c", "stay legacy::s()\n", &[("dep/u.h", &u), ("a.cpp", &a)], None);
    // p4 with the using-declaration stayed.
    let o = "#pragma once\nnamespace other {\ninline int f() { return 1; }\n}\n";
    let u = dep_use("legacy::f()");
    let a = format!(
        "#include \"dep/o.h\"\nnamespace legacy {{\nusing other::f;\ninline int k() {{ return 2; }}\n}}\n{TAIL}"
    );
    let _ = report("p4b", "stay legacy::f\n", &[("dep/o.h", o), ("dep/u.h", &u), ("a.cpp", &a)], None);
    // p9: two headers reopen the root; the stayer's root also holds a mover.
    let h1 = "#pragma once\nnamespace legacy {\ninline int s() { return 0; }\ninline int k1() { return 1; }\n}\n";
    let h2 = "#pragma once\n#include \"h1.h\"\nnamespace legacy {\ninline int k2() { return s() + 1; }\n}\n";
    let u = dep_use("legacy::s()");
    let a = format!("#include \"h2.h\"\n{TAIL}");
    let _ = report("p9b", "stay legacy::s()\n", &[("h1.h", h1), ("h2.h", h2), ("dep/u.h", &u), ("a.cpp", &a)], None);
    // An `export { }` block inside the root, in a module interface unit.
    let a = "export module m;\nnamespace legacy {\nexport {\ninline int s() { return 0; }\n}\ninline int k() { return 2; }\n}\n";
    let _ = report("p10b", "stay legacy::s()\n", &[("a.cpp", a)], None);
}

/// Q3: the `sf_b2_nested_opening_read_under_two_views_fails_closed` shape. Fails closed
/// (`unplanned_refusal` at sub.h:3:1); a user cure exists: stay the other view's unit too.
#[test]
fn zz252_p16_two_view_nested_opening_cure() {
    let sub = "namespace sub {\ninline int f() { return 1; }\ninline int s() { return 2; }\n}\n";
    let u = dep_use("legacy::sub::s()");
    let a = format!("namespace legacy {{\n#include \"sub.h\"\n}}\n#include \"dep/u.h\"\nint ua() {{ return legacy::sub::f() + use_dep(); }}\n");
    let b = "namespace legacy {\nnamespace w {\n#include \"sub.h\"\n}\n}\nint ub() { return legacy::w::sub::f(); }\n";
    let files = [("sub.h", sub), ("dep/u.h", u.as_str()), ("a.cpp", a.as_str()), ("b.cpp", b)];
    let _ = report("p16-fails-closed", "stay legacy::sub::s()\n", &files, None);
    let _ = report("p16-cure", "stay legacy::sub::s()\nstay legacy::w::sub::s()\n", &files, None);
}
