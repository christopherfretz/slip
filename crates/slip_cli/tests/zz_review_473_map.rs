//! Review probes for WP-473 (whole run): a declared swap beside a pack
//! index whose index an undeclared edit changes (`I0` -> `I1`), for a
//! function-parameter pack and a structured-binding pack.

use super::*;

const PARAM: &str = "constexpr int I0 = 0;\nconstexpr int I1 = 1;\n\
                     template <class... T> int each(T... ts) {\n  \
                     return [](int a, int b) { return foo(a, b); }(1, 2) + ts...[I0];\n}\n";
const BINDING: &str = "constexpr int I0 = 0;\nconstexpr int I1 = 1;\nstruct S { int x, y; };\n\
                       template <class Q> int each(Q q) {\n  \
                       auto [...xs] = q;\n  \
                       return [](int a, int b) { return foo(a, b); }(1, 2) + xs...[I0];\n}\n";

fn index_edit(t: &Tree) -> PathBuf {
    site_transform(
        t,
        "zz_index",
        r#"  for (slip::info e : slip::lookup("lib::I0"))
    for (slip::info r : slip::references_to(e))
      slip::replace(slip::extent_of(r), slip::text("I1"));"#,
    )
}

fn report(name: &str, t: &Tree, s: &Stages) {
    eprintln!("== {name}\n{}\n-- accepted {:?}", s.check.stdout, verify_counters(t, "verify.sites.accepted"));
}

#[test]
fn zz_review_473_map_binding_control() {
    let t = site_tree("zz473-bind-ctl", "c++2c", BINDING, "int ua() { return lib::each(lib::S{1, 2}); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    report("binding control", &t, &s);
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:10:36", 2)], "lib::each");
}

#[test]
fn zz_review_473_map_param_index_edit_is_refused() {
    let t = site_tree("zz473-param", "c++2c", PARAM, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &index_edit(&t));
    report("param twin", &t, &s);
    assert!(s.check.has_line("state not_verified"), "{}", s.check.stdout);
    // The pattern's own holed comparison refuses the run; Rule S must not
    // also accept the specialisation, whose instance reads another element.
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0], "{}", s.check.stdout);
}

#[test]
fn zz_review_473_map_binding_index_edit_is_refused() {
    let t = site_tree("zz473-bind", "c++2c", BINDING, "int ua() { return lib::each(lib::S{1, 2}); }\n");
    let s = site_run(&t, &index_edit(&t));
    report("binding twin", &t, &s);
    assert!(s.check.has_line("state not_verified"), "{}", s.check.stdout);
    // The pattern's own holed comparison refuses the run; Rule S must not
    // also accept the specialisation, whose instance reads another element.
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0], "{}", s.check.stdout);
}
