//! Review probe: more shapes for the judge after the Kiln pin move.
//! Negative cases: Clang 19 rejects the post image; the judge must diagnose it.
//! Positive cases: Clang 19 accepts the image; the judge must verify it unchanged.
use super::{Status, Tree, VerdictKind, write};

use super::oracle;

fn clang_ok(dir: &std::path::Path) -> (bool, String) {
    let out = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(dir.join("a.cpp"))
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .find(|l| l.contains("error"))
            .unwrap_or("")
            .to_string(),
    )
}

const NEG: &[(&str, &str, &str)] = &[
    (
        "n01-var",
        "namespace old { extern int v; }\nint old::v = 1;\n",
        "namespace acme { extern int v; }\nnamespace old { using ::acme::v; }\nint old::v = 1;\n",
    ),
    (
        "n02-ovl-set",
        "namespace old { void f(int); void f(double); }\nvoid old::f(int) {}\n",
        "namespace acme { void f(int); }\nnamespace old { using ::acme::f; void f(double); }\nvoid old::f(int) {}\n",
    ),
    (
        "n03-operator",
        "namespace old { struct X {}; X operator+(X, X); }\nold::X old::operator+(old::X, old::X) { return {}; }\n",
        "namespace acme { struct X {}; X operator+(X, X); }\nnamespace old { using ::acme::X; using ::acme::operator+; }\nold::X old::operator+(old::X, old::X) { return {}; }\n",
    ),
    (
        "n05-extern-c",
        "namespace old { extern \"C\" void cf(int); }\nvoid old::cf(int) {}\n",
        "extern \"C\" void cf(int);\nnamespace old { using ::cf; }\nvoid old::cf(int) {}\n",
    ),
    (
        "n06-try-block",
        "namespace old { void r(int); }\nvoid old::r(int) try {} catch (...) {}\n",
        "namespace acme { void r(int); }\nnamespace old { using ::acme::r; }\nvoid old::r(int) try {} catch (...) {}\n",
    ),
    (
        "n07-inline-spec",
        "namespace old { void r(int); }\ninline void old::r(int) {}\n",
        "namespace acme { void r(int); }\nnamespace old { using ::acme::r; }\ninline void old::r(int) {}\n",
    ),
    (
        "n08-inline-ns",
        "namespace old { inline namespace v1 { void f(int); } }\nvoid old::f(int) {}\n",
        "namespace acme { void f(int); }\nnamespace old { inline namespace v1 { using ::acme::f; } }\nvoid old::f(int) {}\n",
    ),
    (
        "n09-unqual-redef",
        "namespace old { void r(int); void r(int) {} }\n",
        "namespace acme { void r(int); }\nnamespace old { using ::acme::r; void r(int) {} }\n",
    ),
    (
        "n10-static-mem",
        "struct B { static void s(); };\nstruct D : B { static void s(); };\nvoid D::s() {}\n",
        "struct B { static void s(); };\nstruct D : B { using B::s; };\nvoid D::s() {}\n",
    ),
    (
        "n11-call-op",
        "struct B { void operator()(); };\nstruct D : B { void operator()(); };\nvoid D::operator()() {}\n",
        "struct B { void operator()(); };\nstruct D : B { using B::operator(); };\nvoid D::operator()() {}\n",
    ),
    (
        "n12-inh-ctor",
        "struct B { B(int); };\nstruct D : B { D(int); };\nD::D(int) : B(0) {}\n",
        "struct B { B(int); };\nstruct D : B { using B::B; };\nD::D(int) : B(0) {}\n",
    ),
    (
        "n13-static-data",
        "struct B { static int s; };\nstruct D : B { static int s; };\nint D::s = 1;\n",
        "struct B { static int s; };\nstruct D : B { using B::s; };\nint D::s = 1;\n",
    ),
    (
        "n14-udir-spec",
        "namespace old::sub { template<class T> void h(T) {} }\nusing namespace old;\ntemplate<> void sub::h<int>(int) {}\n",
        "namespace acme::sub { template<class T> void h(T) {} }\nnamespace old::sub { using ::acme::sub::h; }\nusing namespace old;\ntemplate<> void sub::h<int>(int) {}\n",
    ),
    (
        "n15-dep-base",
        "template<class T> struct B { void m(); };\ntemplate<class T> struct D : B<T> { void m(); };\ntemplate<class T> void D<T>::m() {}\n",
        "template<class T> struct B { void m(); };\ntemplate<class T> struct D : B<T> { using B<T>::m; };\ntemplate<class T> void D<T>::m() {}\n",
    ),
    (
        "n16-class-def",
        "namespace old { struct S; }\nstruct old::S { int x; };\n",
        "namespace acme { struct S; }\nnamespace old { using ::acme::S; }\nstruct old::S { int x; };\n",
    ),
    (
        "n17-udir-inst",
        "namespace old::sub { template<class T> void h(T) {} }\nusing namespace old;\ntemplate void sub::h<int>(int);\n",
        "namespace acme::sub { template<class T> void h(T) {} }\nnamespace old::sub { using ::acme::sub::h; }\nusing namespace old;\ntemplate void sub::h<int>(int);\n",
    ),
    (
        "n18-constexpr-redecl",
        "namespace old { constexpr int c(int); }\nconstexpr int old::c(int x) { return x; }\n",
        "namespace acme { constexpr int c(int); }\nnamespace old { using ::acme::c; }\nconstexpr int old::c(int x) { return x; }\n",
    ),
    (
        "n19-nested-using-chain",
        "namespace old { void f(int); }\nnamespace mid { using ::old::f; }\nvoid old::f(int) {}\n",
        "namespace acme { void f(int); }\nnamespace mid { using ::acme::f; }\nnamespace old { using ::mid::f; }\nvoid old::f(int) {}\n",
    ),
];

const POS: &[(&str, &str)] = &[
    (
        "p01-own-ovl",
        "namespace acme { void f(int); }\nnamespace old { using ::acme::f; void f(double); }\nvoid old::f(double) {}\nvoid acme::f(int) {}\n",
    ),
    (
        "p02-member-hides-using",
        "struct B { void m(); };\nstruct D : B { using B::m; void m(); };\nvoid D::m() {}\nvoid B::m() {}\n",
    ),
    (
        "p03-class-tmpl-member",
        "namespace acme { template<class T> struct S { void m(); }; }\nnamespace old { using ::acme::S; }\ntemplate<class T> void old::S<T>::m() {}\ntemplate struct old::S<int>;\n",
    ),
    (
        "p04-member-inst",
        "namespace acme { template<class T> struct S { void m() {} }; }\nnamespace old { using ::acme::S; }\ntemplate void old::S<int>::m();\n",
    ),
    (
        "p05-class-own-ovl",
        "struct B { void m(int); };\nstruct D : B { using B::m; void m(double); };\nvoid D::m(double) {}\n",
    ),
    (
        "p06-own-tmpl-ovl",
        "namespace acme { template<class T> void h(T); }\nnamespace old { using ::acme::h; template<class T> void h(T*); }\ntemplate<class T> void old::h(T*) {}\n",
    ),
    (
        "p07-udir-own-fn",
        "namespace acme::sub { void f(int); }\nnamespace old::sub { using ::acme::sub::f; void g(int); }\nusing namespace old;\nvoid sub::g(int) {}\n",
    ),
    (
        "p08-static-data-via-class-using",
        "namespace acme { struct S { static int s; }; }\nnamespace old { using ::acme::S; }\nint old::S::s = 1;\n",
    ),
    (
        "p09-own-tmpl-spec",
        "namespace acme { template<class T> void h(T) {} }\nnamespace old { using ::acme::h; template<class T> void k(T) {} }\ntemplate<> void old::k<int>(int) {}\n",
    ),
    (
        "p10-class-own-tmpl-spec",
        "struct B { template<class T> void m(T); };\nstruct D : B { using B::m; template<class T> void m(T*); };\ntemplate<> void D::m<int>(int*) {}\n",
    ),
    (
        "p11-hidden-own-redecl",
        "namespace acme { void f(int); }\nnamespace old { void f(int); using ::acme::f; }\n",
    ),
    (
        "p12-own-ovl-tmpl-spec-same-name",
        "namespace acme { template<class T> void h(T) {} }\nnamespace old { using ::acme::h; template<class T> void h(T, int) {} }\ntemplate<> void old::h<char>(char, int) {}\n",
    ),
    (
        "p13-extern-c-same-entity",
        "extern \"C\" int cf(int);\nnamespace old { using ::cf; }\nextern \"C\" int cf(int x) { return x; }\n",
    ),
];

#[test]
fn zz_wp539_attack_shapes() {
    let mut rows = Vec::new();
    let mut bad = Vec::new();
    for &(name, pre, post) in NEG {
        let tree = Tree::new(&format!("zz539-{name}"), &[("a.cpp", pre)]);
        write(&tree.post.join("a.cpp"), post);
        let (pre_ok, pre_err) = clang_ok(&tree.subject);
        let (post_ok, post_err) = clang_ok(&tree.post);
        for args in [["-fclang-compat=19"], ["-fclang-compat=22"]] {
            let o = tree.observer_of("a.cpp", &args);
            let ms = tree.map(&o).outcome.status;
            let v = tree.verify(&o);
            let vk = v.verdict.as_ref().map(|d| d.kind);
            let row = format!(
                "NEG {name} {args:?}: clang pre_ok={pre_ok} {pre_err:?} post_ok={post_ok} {post_err:?} | map={ms:?} judge={:?} verdict={vk:?} msg={:?}",
                v.outcome.status,
                v.outcome.message.lines().next().unwrap_or("")
            );
            if pre_ok && !post_ok && v.outcome.status != Status::Diagnosed {
                bad.push(row.clone());
            }
            rows.push(row);
        }
    }
    for &(name, src) in POS {
        let tree = Tree::new(&format!("zz539-{name}"), &[("a.cpp", src)]);
        let (ok, err) = clang_ok(&tree.post);
        for args in [["-fclang-compat=19"], ["-fclang-compat=22"]] {
            let o = tree.observer_of("a.cpp", &args);
            let ms = tree.map(&o).outcome.status;
            let v = tree.verify(&o);
            let vk = v.verdict.as_ref().map(|d| d.kind);
            let row = format!(
                "POS {name} {args:?}: clang ok={ok} {err:?} | map={ms:?} judge={:?} verdict={vk:?} msg={:?}",
                v.outcome.status,
                v.outcome.message.lines().next().unwrap_or("")
            );
            if ok && (v.outcome.status != Status::Ok || vk != Some(VerdictKind::Verified)) {
                bad.push(row.clone());
            }
            rows.push(row);
        }
    }
    for r in &rows {
        eprintln!("{r}");
    }
    assert!(bad.is_empty(), "defects:\n{}", bad.join("\n"));
}
