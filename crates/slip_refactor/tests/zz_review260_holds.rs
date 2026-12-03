//! review-260 probes: boundary shapes for holds.rs's WP-4142/WP-4163 skip and
//! keyless.rs's narrowed `use_tie` gate. Prints each case's outcome so main and
//! head can be diffed (run with ZZ260_LOG set to also log every hold row).

mod common;

use common::migrate_driver::run_inline_case;
use slip_model::migrate::MigrateRule;

const RF: &str = "template <class T> requires ([] { return true; }()) int rf(T) { return 3; }\n";

fn show(name: &str, files: &[(&str, &str)], policy: &str) {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let mut out = format!("ZZCASE {name}\n");
    match run_inline_case(name, rule, policy, files, &[], "verified", &[], None) {
        Err(e) => out.push_str(&format!("  plan-error: {e}\n")),
        Ok(r) => {
            out.push_str(&format!("  fold_error: {:?}\n", r.fold_error));
            for l in &r.rendered_refusals {
                out.push_str(&format!("  refusal: {l}\n"));
            }
            for (f, b) in &r.actual_post {
                let t = String::from_utf8_lossy(b);
                let pre = files.iter().find(|(n, _)| *n == f.as_str()).map(|(_, t)| *t);
                if pre == Some(t.as_ref()) {
                    out.push_str(&format!("  post {f}: (unchanged)\n"));
                } else {
                    out.push_str(&format!("  post {f}:\n{}\n", t));
                }
            }
        }
    }
    eprintln!("{out}");
}

#[test]
fn zz260_a_dependent_qualified_call() {
    let x = "namespace legacy {\nint f(int) { return 1; }\ntemplate <class T> int g(T t) { return legacy::f(t) + ::legacy::f(t); }\n}\n";
    let m = "#include \"x.h\"\nint main() { return legacy::g(0) == 2 ? 0 : 1; }\n";
    show("zz260-a", &[("x.h", x), ("m.cpp", m)], "");
}

#[test]
fn zz260_b_global_operator_new() {
    let x = "#include <new>\nnamespace legacy {\nstruct S { int v = 4; };\ninline int h() { S *p = ::new S; int *q = static_cast<int *>(::operator new(sizeof(int))); *q = p->v; int r = *q; ::operator delete(q); ::delete p; return r; }\n}\n";
    let m = "#include \"x.h\"\nint main() { return legacy::h() == 4 ? 0 : 1; }\n";
    show("zz260-b", &[("x.h", x), ("m.cpp", m)], "");
}

#[test]
fn zz260_c_using_decl_nns() {
    let x = "namespace legacy {\nnamespace in { inline int h() { return 2; } }\nusing in::h;\ninline int k() { return h(); }\n}\n";
    let m = "#include \"x.h\"\nint main() { return legacy::k() == 2 ? 0 : 1; }\n";
    show("zz260-c", &[("x.h", x), ("m.cpp", m)], "");
}

#[test]
fn zz260_d_alias_unqualified_in_owned_block() {
    let x = "namespace legacy {\nnamespace in { inline int h() { return 2; } }\nnamespace L = in;\ninline int k() { return L::h(); }\ninline int k2() { namespace L2 = in; return L2::h(); }\n}\n";
    let m = "#include \"x.h\"\nint main() { return legacy::k() + legacy::k2() == 4 ? 0 : 1; }\n";
    show("zz260-d", &[("x.h", x), ("m.cpp", m)], "");
}

#[test]
fn zz260_e_keyless_through_nns_and_udir() {
    let x = format!("#pragma once\nnamespace legacy {{\nnamespace in {{\n{RF}}}\n}}\n");
    let c = "#include \"x.h\"\nnamespace legacy {\nint caller() { using namespace in; return rf(0); }\nint c2() { namespace I = in; return I::rf(0); }\nint c3() { return in::rf(0); }\n}\n";
    let m = "#include \"x.h\"\nnamespace legacy { int caller(); int c2(); int c3(); }\nint main() { return legacy::caller() + legacy::c2() + legacy::c3() == 9 ? 0 : 1; }\n";
    show("zz260-e", &[("x.h", &x), ("c.cpp", c), ("m.cpp", m)], "");
}

#[test]
fn zz260_f_keyless_alias_target_and_directive() {
    let x = format!("#pragma once\nnamespace legacy {{\nnamespace in {{\n{RF}}}\n}}\n");
    let a = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nnamespace L = in;\nusing namespace in;\nstruct P { int v = 1; };\n}\n";
    let c = "#include \"a.h\"\nnamespace legacy {\nint caller() { return rf(0) + L::rf(0); }\nint other() { return P{}.v; }\n}\n";
    let m = "#include \"a.h\"\nnamespace legacy { int caller(); int other(); }\nint main() { return legacy::caller() == 6 && legacy::other() == 1 ? 0 : 1; }\n";
    show("zz260-f", &[("x.h", &x), ("a.h", a), ("c.cpp", c), ("m.cpp", m)], "");
}

#[test]
fn zz260_g_global_qualified_adl_free_call() {
    // `::legacy::f(s)` and `(f)(s)`-style suppression vs plain ADL to an old-root function.
    let x = "namespace legacy {\nstruct S {};\ninline int f(S) { return 1; }\ninline int u() { S s; return ::legacy::f(s) + legacy::f(s) + f(s); }\n}\n";
    let m = "#include \"x.h\"\nint main() { return legacy::u() == 3 ? 0 : 1; }\n";
    show("zz260-g", &[("x.h", x), ("m.cpp", m)], "");
}
