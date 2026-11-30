//! Independent review probes for WP-194 (M4-M1b wraps). Not part of the gate.
//! Each probe runs the in-process migration driver and dumps the post-image and
//! rendered refusals under `$REVIEW194_OUT` (default: the review scratch dir) for
//! `clang++-19` checks done outside the test.

#![allow(clippy::too_many_lines, dead_code)]

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use common::migrate_driver::{CaseResult, run_inline_case};
use slip_model::migrate::MigrateRule;

fn out_root() -> PathBuf {
    std::env::var_os("REVIEW194_OUT").map_or_else(
        || PathBuf::from("/Volumes/AgentWork/slip-helper/.build/review-194/b/out-old"),
        PathBuf::from,
    )
}

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn dump(name: &str, res: &CaseResult) {
    let dir = out_root().join(name);
    let _ = fs::create_dir_all(&dir);
    for (rel, bytes) in &res.actual_post {
        let p = dir.join(rel);
        let _ = fs::create_dir_all(p.parent().unwrap());
        fs::write(&p, bytes).unwrap();
    }
    let state = res.edit_set.as_ref().map(|e| format!("{:?}", e.state)).unwrap_or_default();
    let causes = res
        .edit_set
        .as_ref()
        .map(|e| {
            e.refusals.iter().map(|r| format!("{:?}", r.cause)).collect::<Vec<_>>().join("; ")
        })
        .unwrap_or_default();
    let mut meta = format!("state={state}\nfold_error={:?}\ncauses={causes}\n", res.fold_error);
    for r in &res.rendered_refusals {
        meta.push_str(r);
        meta.push('\n');
    }
    fs::write(dir.join("_meta.txt"), meta).unwrap();
    eprintln!("=== {name}: state={state} refusals={:?} fold_error={:?}", res.rendered_refusals, res.fold_error);
    for (rel, bytes) in &res.actual_post {
        eprintln!("--- {rel}\n{}", String::from_utf8_lossy(bytes));
    }
}

fn probe(
    name: &str,
    policy: &str,
    files: &[(&str, &str)],
    observers: Option<&[(&str, &[&str])]>,
) -> CaseResult {
    let r = run_inline_case(name, rule(), policy, files, &[], "verified", &[], observers)
        .unwrap_or_else(|e| panic!("{name}: driver error {e}"));
    dump(name, &r);
    r
}

/// Pin names from rendered refusals `refuse(x) f:l:c pin a, b`.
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

/// Runs a probe, then re-runs it with its pins as `stay` until no refusal is left
/// (at most 4 rounds). Returns every round's result.
fn cure(
    name: &str,
    policy: &str,
    files: &[(&str, &str)],
    observers: Option<&[(&str, &[&str])]>,
) -> Vec<CaseResult> {
    let mut pol = policy.to_owned();
    let mut rounds = Vec::new();
    for round in 0..4 {
        let r = probe(&format!("{name}-r{round}"), &pol, files, observers);
        let pins = pins_of(&r);
        let refused = !r.rendered_refusals.is_empty();
        rounds.push(r);
        if !refused {
            break;
        }
        if pins.is_empty() {
            break;
        }
        for p in pins {
            let line = format!("stay {p}\n");
            if !pol.contains(&line) {
                pol.push_str(&line);
            }
        }
    }
    rounds
}

fn read_case(case: &str) -> (String, Vec<(String, String)>) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/transform/migrate").join(case);
    let test = fs::read_to_string(dir.join("test.txt")).unwrap();
    let mut policy = String::new();
    for l in test.lines() {
        if let Some(p) = l.strip_prefix("policy: ") {
            policy = fs::read_to_string(dir.join(p.trim())).unwrap();
        }
    }
    let mut files = Vec::new();
    let pre = dir.join("pre");
    let mut stack = vec![pre.clone()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(&pre).unwrap().to_string_lossy().into_owned();
                files.push((rel, fs::read_to_string(&p).unwrap()));
            }
        }
    }
    files.sort();
    (policy, files)
}

fn summary(rounds: &[CaseResult]) -> String {
    rounds
        .iter()
        .enumerate()
        .map(|(i, r)| {
            format!(
                "r{i}: state={:?} refusals={:?}",
                r.edit_set.as_ref().map(|e| e.state),
                r.rendered_refusals
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

// ---------------------------------------------------------------------------
// Q1 / Q2 / Q3 shapes: dumped for clang checks.

#[test]
fn zz_shapes() {
    // P01: runs separated by comments, M4 leading, two runs.
    probe(
        "p01-runs-comments",
        "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\nstay legacy::s4()\n",
        &[
            ("a.h", "#pragma once\nnamespace legacy { // c\n/* lead */ inline int s1() { return 0; } // trailing\n// between\ninline int s2() { return 0; }\ninline int m1() { return 0; }\ninline int s3() { return 0; } /* x */ inline int s4() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P02: nested chain with nested form and C++20 `a::inline v1`.
    probe(
        "p02-nested-inline",
        "stay legacy::a::v1::s()\n",
        &[
            ("a.h", "#pragma once\nnamespace legacy { namespace a::inline v1 {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n} }\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P03: `namespace [[deprecated]] legacy` and GNU attr before the name.
    probe(
        "p03-attrs",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\nnamespace __attribute__((visibility(\"hidden\"))) legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    probe(
        "p03b-deprecated",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\nnamespace [[deprecated(\"x\")]] legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P04: `inline` written by a READ-ONLY macro before `namespace`; stayer first.
    probe(
        "p04-ro-inline-macro-first",
        "stay legacy::s()\n",
        &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            ("a.h", "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    probe(
        "p04b-ro-inline-macro-last",
        "stay legacy::s()\n",
        &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            ("a.h", "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    probe(
        "p04c-owned-inline-macro-first",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\n#define INL inline\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P05: owned macro root opening with an attribute in the macro body.
    probe(
        "p05-owned-macro-attr",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\n#define BEGIN_NS namespace __attribute__((visibility(\"hidden\"))) legacy {\n#define END_NS }\nBEGIN_NS\nint m() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\nEND_NS\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P08: read-only include then a stayer on the next line (shared offset).
    probe(
        "p08-include-then-stayer",
        "stay legacy::s()\n",
        &[
            ("dep/ro.def", "inline int d1() { return 1; }\n"),
            ("a.h", "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#include <ro.def>\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    probe(
        "p08b-two-includes",
        "",
        &[
            ("dep/ro1.def", "inline int d1() { return 1; }\n"),
            ("dep/ro2.def", "inline int d2() { return 2; }\n"),
            ("a.h", "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#include <ro1.def>\n#include <ro2.def>\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P09: header included by two TUs under different -D.
    probe(
        "p09-two-d",
        "stay legacy::s()\nstay legacy::t()\n",
        &[
            ("h.h", "#pragma once\nnamespace legacy {\ninline int m1() { return 0; }\n#ifdef A\ninline int s() { return 0; }\n#else\ninline int t() { return 0; }\n#endif\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        Some(&[("a.cpp", &["-DA"][..]), ("b.cpp", &[][..])]),
    );
    // P10: owned include at member level that opens a nested namespace holding a stayer.
    probe(
        "p10-include-nested-opening",
        "stay legacy::detail::s()\n",
        &[
            ("inner.inc", "namespace detail {\ninline int s() { return 0; }\ninline int m3() { return 0; }\n}\n"),
            ("a.h", "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#include \"inner.inc\"\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P11: directive inside the copied header range.
    probe(
        "p11-directive-in-header",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\n#define X 1\nnamespace legacy\n#pragma push_macro(\"X\")\n#undef X\n#define X 2\n{\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#pragma pop_macro(\"X\")\nstatic_assert(X == 1);\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P12: leading attributes / specifiers on stayers in the middle.
    probe(
        "p12-leading-attrs",
        "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\nstay legacy::sc()\nstay legacy::sv\nstay legacy::ST\n",
        &[
            ("dep/abi.h", "#pragma once\n#define LLVM_ABI __attribute__((visibility(\"default\")))\n"),
            ("a.h", "#pragma once\n#include <abi.h>\nnamespace legacy {\ninline int m1() { return 0; }\n[[nodiscard]] inline int s1() { return 0; }\ninline int m2() { return 0; }\nLLVM_ABI inline int s2() { return 0; }\ninline int m3() { return 0; }\n__attribute__((used)) inline int s3() { return 3; }\ninline int m4() { return 0; }\nextern \"C\" inline int sc() { return 0; }\ninline int m5() { return 0; }\nalignas(16) inline int sv = 0;\ninline int m6() { return 0; }\ntemplate <class T>\nstruct ST {};\ninline int m7() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P13: trailing stray `;`, multi-declarator all-stayer.
    probe(
        "p13-trailing",
        "stay legacy::sf()\nstay legacy::sa\nstay legacy::sb\nstay legacy::SS\n",
        &[
            ("a.h", "#pragma once\nnamespace legacy {\ninline int m1() { return 0; }\ninline void sf() {};\ninline int m2() { return 0; }\ninline int sa = 1, sb = 2;\ninline int m3() { return 0; }\nstruct SS { } ;\ninline int m4() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P14: empty macro / _Pragma between `{` and the first stayer.
    probe(
        "p14-empty-macro-first",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\n#define EMPTY\nnamespace legacy {\nEMPTY\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    probe(
        "p14b-pragma-op-first",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\nnamespace legacy {\n_Pragma(\"clang diagnostic push\")\ninline int s() { return 0; }\ninline int m() { return 0; }\n_Pragma(\"clang diagnostic pop\")\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    probe(
        "p14c-pragma-dir-first",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\nnamespace legacy {\n#pragma pack(push, 1)\ninline int s() { return 0; }\ninline int m() { return 0; }\n#pragma pack(pop)\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P16: hidden friend + ADL stayer class, mover function using nothing.
    probe(
        "p16-hidden-friend",
        "stay legacy::S\nstay legacy::adl(legacy::S)\n",
        &[
            ("a.h", "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\nstruct S { friend int hf(S) { return 1; } };\ninline int adl(S) { return 2; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P17: nested opening first member stayer at depth 2, last at depth 2.
    probe(
        "p17-deep-first-last",
        "stay legacy::a::s1()\nstay legacy::a::s2()\n",
        &[
            ("a.h", "#pragma once\nnamespace legacy {\nnamespace a {\ninline int s1() { return 0; }\ninline int m() { return 0; }\ninline int s2() { return 0; }\n}\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P19: alias declared inside the block, used by a stayer.
    probe(
        "p19-alias-inside",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\nnamespace other { inline int v = 1; }\nnamespace legacy {\nnamespace al = other;\ninline int m() { return 0; }\ninline int s() { return al::v; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P20: whole macro invocation as stayer member, adjacent to plain stayer.
    probe(
        "p20-macro-member-run",
        "stay legacy::s1()\nstay legacy::s2()\n",
        &[
            ("a.h", "#pragma once\n#define DECL(n) inline int n() { return 0; }\nnamespace legacy {\ninline int m() { return 0; }\nDECL(s1)\ninline int s2() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P21: stayer whose class contains #ifndef, first in root -> M4.
    probe(
        "p21-ifndef-member-first",
        "stay legacy::S\n",
        &[
            ("a.h", "#pragma once\nnamespace legacy {\nstruct S {\n#ifndef NDEBUG\n  int dbg;\n#endif\n  int x;\n};\ninline int m() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    // P23: inline namespace first opened (with `inline`) in an owned block that stays;
    // a reopening without the keyword in another owned file moves.
    probe(
        "p23-owned-inline-first-stays",
        "stay legacy::v1::s()\n",
        &[
            ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
            ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n"),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        None,
    );
    // P24: owned-macro AllStayers block whose member list differs by observer.
    probe(
        "p24-owned-macro-runs-by-observer",
        "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
        &[
            ("h.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n#ifdef A\n#define MAYBE inline int s2() { return 2; }\n#else\n#define MAYBE\n#endif\nBEGIN_NS\ninline int s1() { return 1; }\nMAYBE\ninline int s3() { return 3; }\nEND_NS\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\n"),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        Some(&[("a.cpp", &["-DA"][..]), ("b.cpp", &[][..])]),
    );
    probe(
        "p24b-mixed-runs-by-observer",
        "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
        &[
            ("h.h", "#pragma once\n#ifdef A\n#define MAYBE inline int s2() { return 2; }\n#else\n#define MAYBE\n#endif\nnamespace legacy {\ninline int m0() { return 0; }\ninline int s1() { return 1; }\nMAYBE\ninline int s3() { return 3; }\ninline int m() { return 0; }\n}\n"),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        Some(&[("a.cpp", &["-DA"][..]), ("b.cpp", &[][..])]),
    );
    let rounds = cure(
        "cure-p10",
        "stay legacy::detail::s()\n",
        &[
            ("inner.inc", "namespace detail {\ninline int s() { return 0; }\ninline int m3() { return 0; }\n}\n"),
            ("a.h", "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#include \"inner.inc\"\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    eprintln!("CURE p10: {}", summary(&rounds));
    // P22: block of stayers only (pinned), mixed only for a skipped group, with a crossing stayer.
    probe(
        "p22-allstay-skipped-crossing",
        "stay legacy::s()\nstay legacy::t()\n",
        &[
            ("a.h", "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\ninline int t() { return 0; }\n#ifdef NEVER\ninline int u() { return 0; }\n#endif\nPRE s() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
}

// ---------------------------------------------------------------------------
// Q4: pin sets cure.

#[test]
fn zz_cures() {
    for case in [
        "move-inline-reopening-refused",
        "move-inline-mismatch-refused",
        "move-mixed-expansion-refused",
        "move-mixed-declaration-refused",
        "move-include-split-refused",
        "move-conditional-split-refused",
        "move-linkage-block-refused",
    ] {
        let (policy, files) = read_case(case);
        let fr: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let rounds = cure(&format!("cure-{case}"), &policy, &fr, None);
        eprintln!("CURE {case}: {}", summary(&rounds));
    }
    // macro_body: read-only macro opening a mixed block.
    let rounds = cure(
        "cure-macro-body-ro",
        "stay legacy::s()\n",
        &[
            ("dep/ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            ("a.h", "#pragma once\n#include <ns.h>\nBEGIN_NS\ninline int m() { return 0; }\ninline int s() { return 0; }\nEND_NS\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    eprintln!("CURE macro_body: {}", summary(&rounds));
    // crossing: stayer that starts in an expansion and ends outside it.
    let rounds = cure(
        "cure-crossing",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\ninline int m() { return 0; }\nPRE s() { return 0; }\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    eprintln!("CURE crossing: {}", summary(&rounds));
    // macro_body member: stayer whose first token is inside a macro body but not a whole invocation.
    let rounds = cure(
        "cure-macro-body-member",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\n#define TWO inline int m0() { return 0; } inline int s() { return 0; }\nnamespace legacy {\ninline int m() { return 0; }\nTWO\ninline int m2() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    eprintln!("CURE macro_body member: {}", summary(&rounds));
}

// ---------------------------------------------------------------------------
// Q6: the routine called directly as `reopen` would (08 §4.9 rule 4).

#[test]
fn zz_routine_macro_opening_rule4() {
    use slip_kiln::ParseOptions;
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::tree::Tree;
    use slip_model::{Digest, Phase};
    use slip_refactor::relocate::{WrapPlan, plan_wrap_member};
    // `_LIBCPP_BEGIN_NAMESPACE_STD`-like opening written by a macro: 08 §4.9 rule 4
    // requires `macro_body` (braces and name not tier 0 in an owned file).
    let src = concat!(
        "#define BEGIN_NS namespace legacy {\n",
        "#define END_NS }\n",
        "BEGIN_NS\n",
        "int mover1() { return 1; }\n",
        "int stayer() { return 2; }\n",
        "int mover2() { return 3; }\n",
        "END_NS\n",
    );
    let tree = Tree::new(&common::work_root(), "zz194-rule4", &[("a.cpp", src.as_bytes())]).unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let rootp = tree.root().to_string_lossy().into_owned();
    let own = slip_model::transform::Ownership {
        owned: vec![rootp.as_bytes().to_vec()],
        readonly: vec![format!("{rootp}/dep").into_bytes()],
        rebuilt: Vec::new(),
    };
    let (_, res) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
        let ast = unit.ast();
        let root_ns = ast
            .decls
            .ids()
            .find(|&d| {
                ast.decls.get(d).kind() == DeclKind::Namespace
                    && slip_digest::display_name(ast, d) == "legacy"
            })
            .unwrap();
        let stayer_decl = ast
            .decls
            .members(root_ns)
            .find(|&d| slip_digest::display_name(ast, d) == "legacy::stayer()")
            .unwrap();
        plan_wrap_member(
            unit,
            stayer_decl,
            root_ns,
            &own,
            &|f| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec),
            &slip_refactor::relocate::NameComponent::unkeyed(&[b"acme".to_vec()]),
            &slip_refactor::relocate::NameComponent::unkeyed(&[b"legacy".to_vec()]),
            vec![Digest([0xAA; 32])],
            slip_refactor::relocate::EmptyBlocks::Avoid,
        )
    })
    .unwrap();
    let plan = res.unwrap().unwrap();
    eprintln!("RULE4 plan = {plan:?}");
    assert!(
        matches!(plan, WrapPlan::Refuse { reason: slip_model::edits::Reason::MacroBody, .. }),
        "08 §4.9 rule 4: macro-written opening must refuse macro_body, got {plan:?}"
    );
}

// ---------------------------------------------------------------------------
// Findings as assertions (each FAILS on c3e794c3f; see the review).

fn post(res: &CaseResult, file: &str) -> String {
    String::from_utf8_lossy(&res.actual_post[file]).into_owned()
}

#[test]
fn zz_f1_readonly_inline_macro_m4_moves_stayer() {
    let r = probe(
        "f1",
        "stay legacy::s()\n",
        &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            ("a.h", "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    let p = post(&r, "a.h");
    assert!(
        !p.contains("INL namespace acme {\ninline int s()"),
        "stayer s() silently moved into acme:\n{p}"
    );
}

#[test]
fn zz_f2_owned_macro_runs_read_from_one_unit() {
    let r = probe(
        "f2",
        "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
        &[
            ("h.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n#ifdef A\n#define MAYBE inline int s2() { return 2; }\n#else\n#define MAYBE\n#endif\nBEGIN_NS\ninline int s1() { return 1; }\nMAYBE\ninline int s3() { return 3; }\nEND_NS\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\n"),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        Some(&[("a.cpp", &["-DA"][..]), ("b.cpp", &[][..])]),
    );
    let p = post(&r, "h.h");
    assert!(!p.contains("} namespace acme {\nMAYBE\n"), "stayer s2() (under -DA) lands in acme:\n{p}");
}

#[test]
fn zz_f3_refusal_with_empty_pin_set() {
    let r = probe(
        "f3",
        "stay legacy::s()\nstay legacy::t()\n",
        &[
            ("a.h", "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\ninline int t() { return 0; }\n#ifdef NEVER\ninline int u() { return 0; }\n#endif\nPRE s() { return 0; }\n}\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    assert!(
        !r.rendered_refusals.iter().any(|s| s.ends_with("pin none")),
        "a refusal pins nothing, so the round never converges: {:?}",
        r.rendered_refusals
    );
}

#[test]
fn zz_f4_owned_macro_header_loses_attribute() {
    let r = probe(
        "f4",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\n#define BEGIN_NS namespace __attribute__((visibility(\"hidden\"))) legacy {\n#define END_NS }\nBEGIN_NS\nint m() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\nEND_NS\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    let p = post(&r, "a.h");
    assert!(
        r.edit_set.as_ref().is_some_and(|e| e.state == slip_model::editset::SetState::Refused)
            || !p.contains("} namespace legacy {\n"),
        "reopened header dropped the macro-written visibility attribute:\n{p}"
    );
}

#[test]
fn zz_f5_header_copy_repeats_directive() {
    let r = probe(
        "f5",
        "stay legacy::s()\n",
        &[
            ("a.h", "#pragma once\n#define X 1\nnamespace legacy\n#pragma push_macro(\"X\")\n#undef X\n#define X 2\n{\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#pragma pop_macro(\"X\")\nstatic_assert(X == 1);\n"),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        None,
    );
    let p = post(&r, "a.h");
    assert!(
        p.matches("#pragma push_macro").count() <= 1,
        "header copy repeated a directive:\n{p}"
    );
}

#[test]
fn zz_f6_inline_first_opening_owned_and_staying() {
    let r = probe(
        "f6",
        "stay legacy::v1::s()\n",
        &[
            ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n"),
            ("b.h", "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n"),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        None,
    );
    let p = post(&r, "b.h");
    assert!(
        !p.contains("namespace acme { namespace v1 {"),
        "acme::v1 is opened non-inline (legacy::v1 was inline):\n{p}"
    );
}
