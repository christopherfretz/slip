//! Reviewer probes for WP-193 (untracked; zz_).

mod common;

use common::migrate_driver::{CaseResult, run_inline_case};
use slip_model::migrate::MigrateRule;
use std::path::PathBuf;

const OUT: &str = "/Volumes/AgentWork/slip-helper/.build/review-193/post";

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn show(name: &str, r: Result<CaseResult, String>) {
    eprintln!("\n######## PROBE {name}");
    let res = match r {
        Ok(r) => r,
        Err(e) => {
            eprintln!("  DRIVER ERR: {e}");
            return;
        }
    };
    if let Some(e) = &res.fold_error {
        eprintln!("  FOLD/SETUP ERROR: {e}");
    }
    if let Some(set) = &res.edit_set {
        eprintln!("  state={:?} edits={} kept={} refusals={} pins={:?}", set.state, set.edits.len(), set.kept.len(), set.refusals.len(), set.pins);
        for e in &set.edits {
            eprintln!("    edit file={} lo={} hi={} pieces={:?} subjects={} observers={}", e.file, e.lo, e.hi, e.pieces, e.subjects.len(), e.observers);
        }
        for r in &set.refusals {
            eprintln!("    refusal cause={:?} reason={:?} file={:?} lo={} hi={}", r.cause, r.reason, r.file, r.lo, r.hi);
        }
        for s in &set.subjects {
            eprintln!("    subject {} {}", s.id, s.display);
        }
    }
    eprintln!("  rendered={:?}", res.rendered_refusals);
    let dir = PathBuf::from(OUT).join(name);
    let _ = std::fs::create_dir_all(&dir);
    for (rel, bytes) in &res.actual_post {
        let p = dir.join(rel);
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        std::fs::write(&p, bytes).unwrap();
        if res.expected_post.get(rel) != Some(bytes) || true {
            eprintln!("  --- post {rel}:\n{}", String::from_utf8_lossy(bytes));
        }
    }
}

#[test]
fn zz_p01_mixed_one_config() {
    let a_h = "#pragma once\nnamespace legacy {\ninline int s() { return 0; }\n#ifdef CFG\ninline int m() { return 1; }\n#endif\n}\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DCFG"]), ("a.cpp", &[])];
    show(
        "p01",
        run_inline_case("p01", rule(), "stay legacy::s()\n", &[("a.h", a_h), ("a.cpp", "#include \"a.h\"\nint use() { return 0; }\n")], &[], "verified", &[], Some(obs)),
    );
}

#[test]
fn zz_p02_reopened_two_headers() {
    let h1 = "#pragma once\nnamespace legacy {\ninline int a() { return 1; }\n}\n";
    let h2 = "#pragma once\nnamespace legacy {\ninline int b() { return 2; }\n}\n";
    show(
        "p02",
        run_inline_case(
            "p02",
            rule(),
            "stay legacy::b()\n",
            &[("h1.h", h1), ("h2.h", h2), ("a.cpp", "#include \"h1.h\"\n#include \"h2.h\"\n"), ("b.cpp", "#include \"h2.h\"\n")],
            &[],
            "verified",
            &[],
            None,
        ),
    );
}

#[test]
fn zz_p03_nested_form_mixed() {
    let a = "namespace legacy::detail {\ninline int s() { return 0; }\ninline int m() { return 1; }\n}\n";
    show("p03", run_inline_case("p03", rule(), "stay legacy::detail::s()\n", &[("a.cpp", a)], &[], "verified", &[], None));
}

#[test]
fn zz_p04_inline() {
    let a = "inline namespace legacy {\ninline int f() { return 1; }\n}\nnamespace legacy {\ninline namespace v1 {\ninline int g() { return 2; }\n}\n}\n";
    show("p04", run_inline_case("p04", rule(), "", &[("a.cpp", a)], &[], "verified", &[], None));
}

#[test]
fn zz_p04b_inline_multi_to() {
    let a = "inline namespace legacy {\ninline int f() { return 1; }\n}\nnamespace [[deprecated]] legacy {\ninline int g() { return 2; }\n}\n";
    show(
        "p04b",
        run_inline_case("p04b", MigrateRule::parse("legacy", "acme::v2").unwrap(), "", &[("a.cpp", a)], &[], "verified", &[], None),
    );
}

#[test]
fn zz_p05_owned_macro_two_blocks_one_tu() {
    let ns = "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n";
    let a = "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\nEND_NS\nBEGIN_NS\ninline int m2() { return 2; }\nEND_NS\n";
    show("p05", run_inline_case("p05", rule(), "", &[("ns.h", ns), ("a.cpp", a)], &[], "verified", &[], None));
}

#[test]
fn zz_p05b_owned_macro_stayer_block_same_tu() {
    let ns = "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n";
    let a = "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\nEND_NS\nBEGIN_NS\ninline int s() { return 2; }\nEND_NS\n";
    show("p05b", run_inline_case("p05b", rule(), "stay legacy::s()\n", &[("ns.h", ns), ("a.cpp", a)], &[], "verified", &[], None));
}

#[test]
fn zz_p06_name_via_define_owned() {
    let a = "#define NSNAME legacy\nnamespace NSNAME {\ninline int m() { return 1; }\n}\n";
    show("p06", run_inline_case("p06", rule(), "", &[("a.cpp", a)], &[], "verified", &[], None));
}

#[test]
fn zz_p06b_name_via_define_readonly() {
    let a = "#include \"dep/n.h\"\nnamespace NSNAME {\ninline int m() { return 1; }\n}\n";
    show("p06b", run_inline_case("p06b", rule(), "", &[("dep/n.h", "#pragma once\n#define NSNAME legacy\n"), ("a.cpp", a)], &[], "refused", &[], None));
}

#[test]
fn zz_p06c_name_via_define_used_as_qualifier() {
    // The macro is also used as a qualifier for a stayer elsewhere.
    let h = "#pragma once\n#define NSNAME legacy\n";
    let a = "#include \"n.h\"\nnamespace NSNAME {\ninline int m() { return 1; }\n}\n";
    let b = "#include \"n.h\"\nnamespace legacy {\ninline int s() { return 0; }\n}\nint ub() { return NSNAME::s(); }\n";
    show("p06c", run_inline_case("p06c", rule(), "stay legacy::s()\n", &[("n.h", h), ("a.cpp", a), ("b.cpp", b)], &[], "verified", &[], None));
}

#[test]
fn zz_p07_readonly_main_observer() {
    let ah = "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("dep/d.cpp", &[])];
    show(
        "p07",
        run_inline_case("p07", rule(), "", &[("a.h", ah), ("a.cpp", "#include \"a.h\"\n"), ("dep/d.cpp", "#include \"a.h\"\n")], &[], "verified", &[], Some(obs)),
    );
}

#[test]
fn zz_p08_views_disagree() {
    let x = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = "#include \"x.h\"\nint ua() { return 0; }\n";
    let b = "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::f(); }\n";
    show("p08", run_inline_case("p08", rule(), "", &[("x.h", x), ("a.cpp", a), ("b.cpp", b)], &[], "verified", &[], None));
}

#[test]
fn zz_p09_braces_two_files() {
    let a = "#include \"open.h\"\ninline int m() { return 1; }\n#include \"close.h\"\n";
    show("p09", run_inline_case("p09", rule(), "", &[("open.h", "namespace legacy {\n"), ("close.h", "}\n"), ("a.cpp", a)], &[], "verified", &[], None));
}

#[test]
fn zz_p09b_close_in_other_file() {
    let a = "namespace legacy {\ninline int m() { return 1; }\n#include \"close.h\"\nint after() { return 0; }\n";
    show("p09b", run_inline_case("p09b", rule(), "", &[("close.h", "}\n"), ("a.cpp", a)], &[], "verified", &[], None));
}

#[test]
fn zz_p10_union_across_observers() {
    let ns = "#pragma once\n#define DEP_BEGIN_NS namespace legacy {\n#define DEP_END_NS }\n";
    let h = "#pragma once\n#include \"dep/ns.h\"\nDEP_BEGIN_NS\n#ifdef A\ninline int m1() { return 1; }\n#else\ninline int m2() { return 2; }\n#endif\nDEP_END_NS\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &[])];
    show(
        "p10",
        run_inline_case("p10", rule(), "", &[("dep/ns.h", ns), ("h.h", h), ("a.cpp", "#include \"h.h\"\n")], &[], "refused", &[], Some(obs)),
    );
}

#[test]
fn zz_p11_skipped_group_pin_cures_nothing() {
    let ns = "#pragma once\n#define DEP_BEGIN_NS namespace legacy {\n#define DEP_END_NS }\n";
    let a = "#include \"dep/ns.h\"\nDEP_BEGIN_NS\ninline int m() { return 1; }\n#ifdef NEVER\ninline int n() { return 2; }\n#endif\nDEP_END_NS\n";
    show("p11-round1", run_inline_case("p11a", rule(), "", &[("dep/ns.h", ns), ("a.cpp", a)], &[], "refused", &[], None));
    show("p11-round2", run_inline_case("p11b", rule(), "stay legacy::m()\n", &[("dep/ns.h", ns), ("a.cpp", a)], &[], "refused", &[], None));
}

#[test]
fn zz_p12_observers_disagree_opening() {
    let ns = "#pragma once\n#define DEP_BEGIN_NS namespace legacy {\n";
    let h = "#pragma once\n#include \"dep/ns.h\"\n#ifdef A\nDEP_BEGIN_NS\n#else\nnamespace legacy {\n#endif\ninline int m() { return 1; }\n}\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &[])];
    show(
        "p12",
        run_inline_case("p12", rule(), "", &[("dep/ns.h", ns), ("h.h", h), ("a.cpp", "#include \"h.h\"\n")], &[], "refused", &[], Some(obs)),
    );
}

#[test]
fn zz_p13_multi_from() {
    let a = "namespace llvm {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\nnamespace llvm::legacy {\ninline int g() { return 2; }\n}\nnamespace llvm::legacy::d {\ninline int h() { return 3; }\n}\n";
    show(
        "p13",
        run_inline_case("p13", MigrateRule::parse("llvm::legacy", "llvm::acme").unwrap(), "", &[("a.cpp", a)], &[], "verified", &[], None),
    );
}

#[test]
fn zz_p14_owned_macro_args_tier1() {
    let a = "#define OPEN(N) namespace N {\nOPEN(legacy)\ninline int m() { return 1; }\n}\n";
    show("p14", run_inline_case("p14", rule(), "", &[("a.cpp", a)], &[], "refused", &[], None));
}

#[test]
fn zz_p15_extern_cxx_and_attr() {
    let a = "extern \"C++\" {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\nnamespace [[deprecated]] legacy {\ninline int g() { return 2; }\n}\n";
    show("p15", run_inline_case("p15", rule(), "", &[("a.cpp", a)], &[], "verified", &[], None));
}

#[test]
fn zz_p16_owned_macro_nested_chain() {
    // owned macro opening two levels, `namespace legacy { inline namespace v1 {`
    let ns = "#pragma once\n#define BEGIN_NS namespace legacy { inline namespace v1 {\n#define END_NS } }\n";
    let a = "#include \"ns.h\"\nBEGIN_NS\ninline int m() { return 1; }\nEND_NS\n";
    show("p16", run_inline_case("p16", rule(), "", &[("ns.h", ns), ("a.cpp", a)], &[], "verified", &[], None));
}

#[test]
fn zz_p17_readonly_macro_mixed_stayer_in_other_tu() {
    // A read-only macro block in a shared header whose stayer is only seen in one TU.
    let ns = "#pragma once\n#define DEP_BEGIN_NS namespace legacy {\n#define DEP_END_NS }\n";
    let h = "#pragma once\n#include \"dep/ns.h\"\nDEP_BEGIN_NS\n#ifdef A\ninline int s() { return 0; }\n#endif\ninline int m() { return 1; }\nDEP_END_NS\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &[])];
    show(
        "p17",
        run_inline_case("p17", rule(), "stay legacy::s()\n", &[("dep/ns.h", ns), ("h.h", h), ("a.cpp", "#include \"h.h\"\n")], &[], "refused", &[], Some(obs)),
    );
}

#[test]
fn zz_q4_waiting_cases() {
    use common::migrate_driver::{migrate_fixtures_dir, run_case};
    for case in [
        "move-block-renamed",
        "move-nested-form",
        "move-all-stayers-untouched",
        "move-out-of-line-qualifier",
        "move-unnamed-inside",
        "move-extern-c-inside",
        "move-braces-from-macro-refused",
    ] {
        let res = run_case(&migrate_fixtures_dir().join(case)).unwrap();
        eprintln!("CASE {case}: {}", res.summary());
        eprintln!("  rendered={:?} expected={:?}", res.rendered_refusals, res.expected_refusals);
        for (sub, m) in [("actual", &res.actual_post), ("expected", &res.expected_post)] {
            let dir = PathBuf::from(OUT).join("q4").join(case).join(sub);
            for (rel, bytes) in m {
                let p = dir.join(rel);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(&p, bytes).unwrap();
            }
        }
    }
}

#[test]
fn zz_p11c_skipped_group_name_macro_only() {
    let n = "#pragma once\n#define NSNAME legacy\n";
    let a = "#include \"dep/n.h\"\nnamespace NSNAME {\ninline int m() { return 1; }\n#ifdef NEVER\ninline int n() { return 2; }\n#endif\n}\n";
    show("p11c-round1", run_inline_case("p11c1", rule(), "", &[("dep/n.h", n), ("a.cpp", a)], &[], "refused", &[], None));
    show("p11c-round2", run_inline_case("p11c2", rule(), "stay legacy::m()\n", &[("dep/n.h", n), ("a.cpp", a)], &[], "refused", &[], None));
}

#[test]
fn zz_p18_union_pin_none_with_set() {
    let n = "#pragma once\n#define NSNAME legacy\n";
    let h = "#pragma once\n#include \"dep/n.h\"\nnamespace NSNAME {\n#ifdef A\ninline int s() { return 0; }\n#else\ninline int m() { return 1; }\n#endif\n}\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &[])];
    show("p18-round1", run_inline_case("p18a", rule(), "stay legacy::s()\n", &[("dep/n.h", n), ("h.h", h), ("a.cpp", "#include \"h.h\"\n")], &[], "refused", &[], Some(obs)));
    show("p18-round2", run_inline_case("p18b", rule(), "stay legacy::s()\nstay legacy::m()\n", &[("dep/n.h", n), ("h.h", h), ("a.cpp", "#include \"h.h\"\n")], &[], "refused", &[], Some(obs)));
}

#[test]
fn zz_p09c_split_root_nested_recorded() {
    let a = "namespace legacy {\nnamespace sub {\ninline int m() { return 1; }\n}\n#include \"close.h\"\nint after() { return 0; }\n";
    show("p09c", run_inline_case("p09c", rule(), "", &[("close.h", "}\n"), ("a.cpp", a)], &[], "verified", &[], None));
}

#[test]
fn zz_p19_refused_block_movers_only_nested() {
    let a = "#define OPEN(N) namespace N {\nOPEN(legacy)\nnamespace sub {\ninline int m() { return 1; }\n}\n}\n";
    show("p19", run_inline_case("p19", rule(), "", &[("a.cpp", a)], &[], "refused", &[], None));
}

#[test]
fn zz_p20_readonly_name_cure_check() {
    let n = "#pragma once\n#define NSNAME legacy\n";
    let a = "#include \"dep/n.h\"\nnamespace NSNAME {\ninline int m() { return 1; }\n}\n";
    show("p20-no-skip-stay-m", run_inline_case("p20a", rule(), "stay legacy::m()\n", &[("dep/n.h", n), ("a.cpp", a)], &[], "verified", &[], None));
    let ns = "#pragma once\n#define DEP_BEGIN_NS namespace legacy {\n#define DEP_END_NS }\n";
    let h = "#pragma once\n#include \"dep/ns.h\"\nDEP_BEGIN_NS\n#ifdef A\ninline int s() { return 0; }\n#endif\ninline int m() { return 1; }\nDEP_END_NS\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &[])];
    show("p20-p17-cure", run_inline_case("p20b", rule(), "stay legacy::s()\nstay legacy::m()\n", &[("dep/ns.h", ns), ("h.h", h), ("a.cpp", "#include \"h.h\"\n")], &[], "verified", &[], Some(obs)));
    let h2 = "#pragma once\n#include \"dep/n.h\"\nnamespace NSNAME {\ninline int m() { return 1; }\n#ifdef A\ninline int s() { return 0; }\n#endif\n}\n";
    show("p20-skip-trailing-stay-m", run_inline_case("p20c", rule(), "stay legacy::m()\n", &[("dep/n.h", n), ("h.h", h2), ("a.cpp", "#include \"h.h\"\n")], &[], "verified", &[], None));
}
