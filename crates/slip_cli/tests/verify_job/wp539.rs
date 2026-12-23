//! WP-539: Kiln WP-4597 judge pins for function definitions, redeclarations,
//! explicit specializations, and explicit instantiations through a
//! using-declaration (`probes/537-using-definition` plus negative and positive
//! twins).
use super::{
    Declared, FindingKind, Status, Tree, VerdictKind, declared_of, kind, rename_ns, write,
};

use super::oracle::image::{GCCS, differs};
use super::{oracle, proc};

const PROBE_BEFORE_T_H: &str = "\
namespace old::split { inline int spare(){ return 2; } }
namespace old::split { inline int moved(){return 4;} }
namespace old { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }
";

const PROBE_AFTER_T_H: &str = "\
namespace old::split { inline int spare(){ return 2; } }
namespace acme::split { inline int moved(){return 4;} }
namespace acme { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }  namespace old { using ::acme::A; }   namespace old { using ::acme::C; }   namespace old { using ::acme::B; }   namespace old::sub { using ::acme::sub::f; }
";

const PROBE_M_CPP: &str = "\
#include \"t.h\"
using namespace old;
#include \"gen.inc\"
";

const PROBE_GEN_INC: &str = "\
int i=split::spare();
static A g(C &c) { return A(); }
B sub::f(C &c) { A a; return B(); }
";

const PROBE_B_CPP: &str = "#include \"t.h\"\n";

fn clang_syntax(dir: &std::path::Path, file: &str, expect_ok: bool) -> String {
    let out = oracle::oracle()
        .build()
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(format!("-I{}", dir.display()))
        .arg(dir.join(file))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(
        out.status.success(),
        expect_ok,
        "clang syntax check for {file} (expect_ok={expect_ok}):\n{stderr}"
    );
    stderr
}

fn assert_judge_rejects(name: &str, pre: &str, post: &str, expected_diag: &str) {
    let tree = Tree::new(name, &[("a.cpp", pre)]);
    write(&tree.post.join("a.cpp"), post);
    clang_syntax(&tree.subject, "a.cpp", true);
    let clang_err = clang_syntax(&tree.post, "a.cpp", false);
    assert!(
        clang_err.contains(expected_diag),
        "{name}: clang stderr missing {expected_diag:?}:\n{clang_err}"
    );
    for args in [["-fclang-compat=19"], ["-fclang-compat=22"]] {
        let o = tree.observer_of("a.cpp", &args);
        let m = tree.map(&o);
        assert_eq!(m.outcome.status, Status::Ok, "{name} {args:?}: {:?}", m.outcome);
        let v = tree.verify(&o);
        assert_eq!(v.outcome.status, Status::Diagnosed, "{name} {args:?}: {:?}", v.outcome);
        assert!(v.outcome.errors >= 1, "{name} {args:?}: {:?}", v.outcome);
        assert!(v.verdict.is_none(), "{name} {args:?}: {:?}", v.verdict);
        assert!(
            v.outcome.message.contains(expected_diag),
            "{name} {args:?}: expected {expected_diag:?} in {}",
            v.outcome.message
        );
    }
}

#[test]
fn wp539_probe_537_after_image_rejected_by_judge() {
    let tree = Tree::new(
        "wp539-probe-537",
        &[
            ("t.h", PROBE_BEFORE_T_H),
            ("gen.inc", PROBE_GEN_INC),
            ("m.cpp", PROBE_M_CPP),
            ("b.cpp", PROBE_B_CPP),
        ],
    );
    write(&tree.post.join("t.h"), PROBE_AFTER_T_H);
    clang_syntax(&tree.subject, "m.cpp", true);
    let clang_err = clang_syntax(&tree.post, "m.cpp", false);
    assert!(clang_err.contains("gen.inc:3:"), "{clang_err}");

    for args in [["-fclang-compat=19"], ["-fclang-compat=22"]] {
        let om = tree.observer_of("m.cpp", &args);
        let ob = tree.observer_of("b.cpp", &args);
        assert_eq!(tree.map(&om).outcome.status, Status::Ok);
        assert_eq!(tree.map(&ob).outcome.status, Status::Ok);

        // b.cpp only reads t.h, so it parses cleanly.
        let vb = tree.verify(&ob);
        assert_eq!(vb.outcome.status, Status::Ok, "{args:?}: {:?}", vb.outcome);

        // m.cpp defines B sub::f(C &c) through old::sub's using-declaration.
        let vm = tree.verify(&om);
        assert_eq!(vm.outcome.status, Status::Diagnosed, "{args:?}: {:?}", vm.outcome);
        assert_eq!(vm.outcome.errors, 1, "{args:?}: {:?}", vm.outcome);
        assert!(vm.verdict.is_none(), "{args:?}: {:?}", vm.verdict);
        assert!(
            vm.outcome.message.contains("gen.inc:3:")
                && vm.outcome.message.contains(
                    "declaration conflicts with target of using declaration already in scope"
                ),
            "{args:?}: unexpected judge diagnostic: {}",
            vm.outcome.message
        );
    }
}

#[test]
fn wp539_judge_rejects_function_template_defined_through_using_decl() {
    let pre = "\
namespace old { template<class T> void h(T); }
template<class T> void old::h(T) {}
";
    let post = "\
namespace acme { template<class T> void h(T); }
namespace old { using ::acme::h; }
template<class T> void old::h(T) {}
";
    assert_judge_rejects(
        "wp539-fn-template-def",
        pre,
        post,
        "declaration conflicts with target of using declaration already in scope",
    );
}

#[test]
fn wp539_judge_rejects_explicit_specialization_through_using_decl() {
    // Only the image this test writes: a qualified declarator does not name a
    // template through a using-declaration, and GCC lets it.
    let _image = differs(&GCCS, "no function template matches function template specialization");
    let pre = "\
namespace old { template<class T> void h(T) {} }
template<> void old::h<int>(int) {}
";
    let post = "\
namespace acme { template<class T> void h(T) {} }
namespace old { using ::acme::h; }
template<> void old::h<int>(int) {}
";
    assert_judge_rejects(
        "wp539-expl-spec",
        pre,
        post,
        "no function template matches function template specialization",
    );
}

#[test]
fn wp539_judge_rejects_explicit_instantiation_through_using_decl() {
    // Only the image this test writes: a qualified declarator does not name a
    // template through a using-declaration, and GCC lets it.
    let _image =
        differs(&GCCS, "explicit instantiation of 'h' does not refer to a function template");
    let pre = "\
namespace old { template<class T> void h(T) {} }
template void old::h<int>(int);
";
    let post = "\
namespace acme { template<class T> void h(T) {} }
namespace old { using ::acme::h; }
template void old::h<int>(int);
";
    assert_judge_rejects(
        "wp539-expl-inst",
        pre,
        post,
        "explicit instantiation of 'h' does not refer to a function template",
    );
}

#[test]
fn wp539_judge_rejects_bodiless_redeclaration_through_using_decl() {
    let pre = "\
namespace old { void r(int); }
void old::r(int);
";
    let post = "\
namespace acme { void r(int); }
namespace old { using ::acme::r; }
void old::r(int);
";
    assert_judge_rejects(
        "wp539-bodiless-redecl",
        pre,
        post,
        "declaration conflicts with target of using declaration already in scope",
    );
}

#[test]
fn wp539_judge_rejects_using_directive_route_through_using_decl() {
    let pre = "\
namespace old::sub { void f(int); template<class T> void h(T); }
using namespace old;
void sub::f(int) {}
template<class T> void sub::h(T) {}
";
    let post = "\
namespace acme::sub { void f(int); template<class T> void h(T); }
namespace old::sub { using ::acme::sub::f; using ::acme::sub::h; }
using namespace old;
void sub::f(int) {}
template<class T> void sub::h(T) {}
";
    assert_judge_rejects(
        "wp539-udir-route",
        pre,
        post,
        "declaration conflicts with target of using declaration already in scope",
    );
}

#[test]
fn wp539_judge_rejects_class_scope_member_defined_through_using_decl() {
    let pre = "\
struct Base { void m(); };
struct Derived : Base { void m(); };
void Derived::m() {}
";
    let post = "\
struct Base { void m(); };
struct Derived : Base { using Base::m; };
void Derived::m() {}
";
    assert_judge_rejects(
        "wp539-class-member",
        pre,
        post,
        "out-of-line definition of 'm' does not match any declaration in 'Derived'",
    );

    let pre_spec = "\
struct BaseM { template<class T> void m(T); };
struct DerivedM : BaseM { template<class T> void m(T); };
template<> void DerivedM::m<int>(int) {}
";
    let post_spec = "\
struct BaseM { template<class T> void m(T); };
struct DerivedM : BaseM { using BaseM::m; };
template<> void DerivedM::m<int>(int) {}
";
    assert_judge_rejects(
        "wp539-class-member-spec",
        pre_spec,
        post_spec,
        "no function template matches function template specialization",
    );
}

#[test]
fn wp539_judge_accepts_call_through_using_decl_and_target_definition() {
    let pre = "\
namespace old { struct C { int v; }; namespace sub { int f(C &); } }
int old::sub::f(old::C &c) { return c.v + 1; }
int use() { old::C c{4}; return old::sub::f(c); }
";
    let post = "\
namespace acme { struct C { int v; }; namespace sub { int f(C &); } }
namespace old { using ::acme::C; }
namespace old::sub { using ::acme::sub::f; }
int acme::sub::f(acme::C &c) { return c.v + 1; }
int use() { old::C c{4}; return old::sub::f(c); }
";
    let tree = Tree::new("wp539-call-and-real-def", &[("a.cpp", pre)]);
    write(&tree.post.join("a.cpp"), post);
    clang_syntax(&tree.subject, "a.cpp", true);
    clang_syntax(&tree.post, "a.cpp", true);

    let rule = rename_ns("acme", "old");
    let base_params = tree.params(declared_of(&tree, rule.clone(), &[]));
    for args in [["-fclang-compat=19"], ["-fclang-compat=22"]] {
        let o = tree.observer_of("a.cpp", &args);
        assert_eq!(tree.map(&o).outcome.status, Status::Ok);
        let probe = tree.verify_with(&o, &base_params).unwrap();
        assert_eq!(probe.outcome.status, Status::Ok, "{args:?}: {:?}", probe.outcome);
        let findings = &probe.verdict.as_ref().unwrap().findings;
        assert_eq!(findings.len(), 4, "{args:?}: expected 4 using/shadow additions: {findings:?}");
        assert!(
            findings.iter().all(|f| {
                f.kind == FindingKind::Added
                    && (f.name.contains("<using ") || f.name.contains("<shadow "))
            }),
            "{args:?}: unexpected non-alias finding: {findings:?}"
        );
        let mut created: Vec<_> = findings.iter().map(|f| f.key.unwrap()).collect();
        created.sort();
        let declared = Declared::new(vec![rule.clone()], vec![], created, vec![])
            .unwrap()
            .with_files(Some(tree.files(&[])));
        let v = tree.verify_with(&o, &tree.params(declared)).unwrap();
        assert_eq!(v.outcome.status, Status::Ok, "{args:?}: {:?}", v.outcome);
        assert!(v.by_outcome.is_none(), "{args:?}: {:?}", v.by_outcome);
        assert_eq!(kind(&v), VerdictKind::Verified, "{args:?}: {:?}", v.verdict);
        assert!(v.verdict.as_ref().unwrap().findings.is_empty(), "{args:?}: {:?}", v.verdict);
    }
}

#[test]
fn wp539_judge_accepts_all_valid_qualified_definition_shapes() {
    let source = r#"
namespace acme {
  struct C { int v; };
  namespace sub { int f(C &); int via_alias(int); }
  struct S { int g(); };
  struct S2 { int q(); };
}
namespace old {
  using ::acme::C;
  using ::acme::S;
}
namespace old::sub { using ::acme::sub::f; }

// 1. Definition in target's own namespace + call through using-declaration.
int acme::sub::f(acme::C &c) { return c.v + 1; }

// 2. Definition through namespace alias.
namespace al = acme::sub;
int al::via_alias(int x) { return x + 2; }

// 3. Definition in a namespace reached by a using-directive.
namespace udir_reopen {
  namespace inner { int k(int); }
  using namespace inner;
}
int udir_reopen::inner::k(int x) { return x + 3; }

// 4. Definition through an inline namespace.
namespace Inl {
  inline namespace v1 { int a(int); }
}
int Inl::a(int x) { return x + 4; }

// 5. New overload added beside a using-declaration.
int base_ovl(int x) { return x; }
namespace std2 {
  using ::base_ovl;
  long base_ovl(long x) { return x + 5; }
}

// 6. Out-of-line members of a class named through a using-declaration or alias.
int old::S::g() { return 6; }
using AliasS2 = acme::S2;
int AliasS2::q() { return 7; }

// 7. Friend definition.
namespace Fr {
  struct Tag {
    friend int fr_fn(Tag) { return 8; }
  };
}

// 8. extern "C" redeclaration inside namespace with using-declaration.
extern "C" int cf_ok(int);
namespace ExtCOk {
  using ::cf_ok;
  extern "C" int cf_ok(int);
}
extern "C" int cf_ok(int x) { return x + 9; }

int run_all() {
  acme::C c{1};
  acme::S s;
  AliasS2 s2;
  return old::sub::f(c) + al::via_alias(1) + udir_reopen::k(1) + Inl::a(1)
      + int(std2::base_ovl(1L)) + s.g() + s2.q() + fr_fn(Fr::Tag{}) + ExtCOk::cf_ok(1);
}
"#;
    let tree = Tree::new("wp539-valid-shapes", &[("a.cpp", source)]);
    // Confirm Clang 19 compiles, links, and runs with expected return value.
    let driver = tree.base.join("driver.cpp");
    let exe = tree.base.join("driver");
    write(&driver, &format!("{source}\nint main() {{ return run_all() != 51; }}\n"));
    let built = oracle::oracle()
        .link()
        .args(["-std=c++20"])
        .arg(&driver)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    assert_eq!(proc::built(&exe).status().unwrap().code(), Some(0));

    let params = tree.params(Declared::none());
    for args in [["-fclang-compat=19"], ["-fclang-compat=22"]] {
        let o = tree.observer_of("a.cpp", &args);
        assert_eq!(tree.map(&o).outcome.status, Status::Ok);
        let v = tree.verify_with(&o, &params).unwrap();
        assert_eq!(v.outcome.status, Status::Ok, "{args:?}: {:?}", v.outcome);
        assert!(v.by_outcome.is_none(), "{args:?}: {:?}", v.by_outcome);
        assert_eq!(kind(&v), VerdictKind::Verified, "{args:?}: {:?}", v.verdict);
        assert!(v.verdict.as_ref().unwrap().findings.is_empty(), "{:?}", v.verdict);
    }
}
