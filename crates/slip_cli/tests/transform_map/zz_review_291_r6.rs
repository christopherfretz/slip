//! Review probes, Rule S round 6. The round 4 and 5 probe files use the
//! round 5 tree helpers, kept here; then the generic lambda probes.
use std::path::Path;

use super::{SetState, Stages, Tree, example, site_run, verify_counters, verify_shards};

pub(super) fn site_tree(name: &str, std: &str, lib: &str, a: &str) -> Tree {
    let t = Tree::new(name);
    let decls = if lib.contains(" foo(int") || lib.contains("Error foo(Error") {
        String::new()
    } else {
        "int foo(int a, int b);\nint bar(int a, int b);\n".to_owned()
    };
    t.write("src/lib.h", &format!("#pragma once\nnamespace lib {{\n{decls}{lib}}}\n"));
    t.write("src/a.cpp", &format!("#include \"lib.h\"\n{a}"));
    let extra = format!("-std={std}");
    t.db(&[("src/a.cpp", extra.as_str())]);
    t
}
pub(super) fn assert_site_accepted(t: &Tree, s: &Stages, n: u64, sites: &[(&str, u64)], template: &str) {
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.check.has_line("state verified_by_outcome"), "{s:?}");
    assert!(
        s.check.has_line("tier by_outcome: strict 0, by_outcome 1, not_accepted 0"),
        "{}",
        s.check.stdout
    );
    assert_eq!(s.check.code(), Some(0), "{s:?}");
    // Section 49: one entry per site under `declared_site`, its place the
    // pre-image's path (absolute here) with line and column, and the
    // pattern among its templates.
    let section = by_outcome(t);
    let declared: Vec<(&str, u64)> = section
        .waived
        .iter()
        .filter(|w| w.cause == "declared_site")
        .map(|w| (w.kind.as_str(), w.keys))
        .collect();
    assert_eq!(declared.len(), sites.len(), "{section:?}");
    for (site, k) in sites {
        let tail = format!("/{site}");
        assert!(declared.iter().any(|(p, n)| p.ends_with(&tail) && n == k), "{site}\n{section:?}");
    }
    assert!(
        section.templates.iter().any(|x| x.name.starts_with(template)),
        "{template}\n{section:?}"
    );
    assert_eq!(verify_counters(t, "verify.sites.accepted"), [n]);
    assert_eq!(verify_counters(t, "verify.findings.consequence"), [0]);
}

/// Section 49 (`ByOutcome`) of the one verify shard.
pub(super) fn by_outcome(t: &Tree) -> slip_model::verdict::ByOutcome {
    let mut shards = verify_shards(t);
    assert_eq!(shards.len(), 1);
    shards.pop().unwrap().by_outcome.expect("a by_outcome section")
}

/// `t`'s run was refused: `not_verified`, status 1, nothing accepted by
/// Rule S, and `finding` printed.
pub(super) fn assert_site_refused(t: &Tree, s: &Stages, finding: &str) {
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(s.check.code(), Some(1), "{s:?}");
    assert!(s.check.has_line(finding), "{finding}\n{}", s.check.stdout);
    assert_eq!(verify_counters(t, "verify.sites.accepted"), [0], "{}", s.check.stdout);
}

/// The counter `verify.sites.refused.<reason>` of the one verify shard.
pub(super) fn site_refused(t: &Tree, reason: &str) -> u64 {
    verify_counters(t, &format!("verify.sites.refused.{reason}"))[0]
}

const CALL: &str = "int ua() { return lib::each<int, long>(1); }\n";
const LIB: &str = "template <class... T> int each(int a) {\n  return [](auto v) {\n    \
                   int n = int(sizeof...(T));\n    int r = foo(1, 2);\n    return r + n + int(v);\n";

fn report(t: &Tree, s: &Stages) {
    eprintln!("STATE {:?} accepted={:?} pack={:?} generic_lambda={:?}\n{}", s.set.state,
        verify_counters(t, "verify.sites.accepted"), verify_counters(t, "verify.sites.refused.pack"),
        verify_counters(t, "verify.sites.refused.generic_lambda"), s.check.stdout);
}

/// The generic lambda's body ends in an included file. Its call operator
/// specialisation names the enclosing pack and must not be accepted.
#[test]
fn zz_r291r6_generic_lambda_tail_names_the_enclosing_pack() {
    let t = site_tree("zz-r6-gl-tail", "c++20", &format!("{LIB}#include \"tail.inc\"\n"), CALL);
    t.write("src/tail.inc", "  }(a);\n}\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    report(&t, &s);
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0], "{}", s.check.stdout);
}

/// Pack-free: the site sits in a generic lambda body, which condition 4
/// refuses (`generic_lambda`) when the body is written in place.
#[test]
fn zz_r291r6_generic_lambda_tail_without_a_pack() {
    let lib = "template <class U> int each(U a) {\n  return [](auto v) {\n    \
               int n = 3;\n    int r = foo(1, 2);\n    return r + n + int(v);\n#include \"tail.inc\"\n";
    let t = site_tree("zz-r6-gl-tail-free", "c++20", lib, "int ua() { return lib::each(1); }\n");
    t.write("src/tail.inc", "  }(a);\n}\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    report(&t, &s);
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0], "{}", s.check.stdout);
}

#[test]
fn zz_r291r6_control_generic_lambda_in_place_without_a_pack() {
    let lib = "template <class U> int each(U a) {\n  return [](auto v) {\n    \
               int n = 3;\n    int r = foo(1, 2);\n    return r + n + int(v);\n  }(a);\n}\n";
    let t = site_tree("zz-r6-gl-inplace-free", "c++20", lib, "int ua() { return lib::each(1); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    report(&t, &s);
    assert_site_refused(&t, &s, "finding derived_changed");
    assert_eq!(site_refused(&t, "generic_lambda"), 2, "{}", s.check.stdout);
}
