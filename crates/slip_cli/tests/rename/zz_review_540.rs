//! Review probes (WP-540 r1): shapes beside the PR's own tests. Each body renames an unrelated
//! function and must verify strictly.
use super::{Tree, last_state};

fn outcome(name: &str, body: &str) -> Option<String> {
    let tree = Tree::new(&format!("zz540-{name}"));
    let src = format!(
        "namespace llvm {{ inline unsigned PowerOf2Ceil(unsigned x) {{ return x; }} }}\n{body}\n"
    );
    tree.write("src/a.cpp", &src);
    tree.db(&["src/a.cpp"]);
    let out = tree.slip(&[
        "rename",
        "--db",
        "cdb.json",
        "--from",
        "llvm::PowerOf2Ceil",
        "--to",
        "powerOf2Ceil",
        "--owned",
        "src",
        "--store",
        "store",
        "-j",
        "1",
        "--write",
    ]);
    let ok = out.code() == Some(0)
        && last_state(&out) == Some("verified")
        && out.has_line("tier strict: strict 1, by_outcome 0, not_accepted 0");
    eprintln!(
        "=== {name}: {} state={:?}\n{out:?}",
        if ok { "STRICT" } else { "NOT-STRICT" },
        last_state(&out)
    );
    (!ok).then(|| name.to_string())
}

const V: &str = "float v __attribute__((vector_size(8))); (void)v;";

#[test]
fn zz540_outer_alias_used_in_nested_bodies() {
    let cases = [
        ("lambda", format!("void f(){{ typedef int I; [](){{ I x = 0; (void)x; {V} }}(); }}")),
        ("lambda-fold-outer", format!("void f(){{ typedef int I; {V} [](){{ I x = 0; (void)x; }}(); }}")),
        ("localmethod", format!("void f(){{ typedef int I; struct C {{ void m(){{ I x = 0; (void)x; {V} }} }}; C{{}}.m(); }}")),
        ("localmember", format!("void f(){{ typedef int I; struct C {{ I m; }}; C c{{}}; (void)c; {V} }}")),
        ("generic", format!("void f(){{ typedef int I; auto l = [](auto y){{ I x = y; {V} return x; }}; l(1); }}")),
        ("tmpl-generic", format!("template<class T> void g(){{ typedef T I; auto l = [](auto y){{ I x = y; {V} return x; }}; l(1); }} void r(){{ g<int>(); }}")),
        ("redecl", format!("void f(){{ typedef int I; typedef int I; I x = 0; (void)x; {V} }}")),
        ("cast-sizeof", format!("void f(){{ typedef int I; int a = (I)3 + sizeof(I); (void)a; {V} }}")),
        ("decltype", format!("void f(){{ int q = 0; typedef decltype(q) I; I x = q; (void)x; {V} }}")),
        ("for-init", format!("void f(){{ for (typedef int I; ; ) {{ I x = 0; (void)x; {V} break; }} }}")),
        ("enum-base", format!("void f(){{ typedef int I; enum E : I {{ X }}; E e = X; (void)e; {V} }}")),
        ("aligned-lambda", "void f(){ typedef int I __attribute__((aligned(8))); [](){ I a = 0; (void)a; }(); }".to_string()),
        ("aligned-localmethod", "void f(){ typedef int I __attribute__((aligned(8))); struct C { void m(){ I a = 0; (void)a; } }; C{}.m(); }".to_string()),
        ("aligned-member", "void f(){ typedef int I __attribute__((aligned(8))); struct C { I m; }; C c{}; (void)c; }".to_string()),
    ];
    let bad: Vec<String> = cases.iter().filter_map(|(n, b)| outcome(n, b)).collect();
    assert!(bad.is_empty(), "not strict: {bad:?}");
}

// Finding: an aligned block-scope typedef of `f` named in a generic lambda's specialisation (a
// derived unit) is still `key/local` there. Fails at the reviewed head.
#[test]
fn zz540_aligned_alias_in_generic_lambda_specialisation() {
    let body = "void f(){ typedef int I __attribute__((aligned(8))); \
                auto l = [](auto y){ I a = y; return a; }; l(1); }";
    assert_eq!(outcome("aligned-generic", body), None);
}
