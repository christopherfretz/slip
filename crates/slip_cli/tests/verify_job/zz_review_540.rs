//! Review probes (WP-540 r1): a real binding change across nesting must be reported.
use super::{Tree, VerdictKind, write};

fn kind(before: &str, after: &str) -> String {
    let tree = Tree::new("zz540-change", &[("a.cpp", before)]);
    let o = tree.observer();
    let _m = tree.map(&o);
    write(&tree.post.join("a.cpp"), after);
    let v = tree.verify(&o);
    let s = format!("{:?}", v.verdict.as_ref().map(|x| (&x.kind, &x.findings)));
    eprintln!("=== {before}\n -> {after}\n {:?} {s}", v.outcome.status);
    match v.verdict {
        Some(x) if x.kind == VerdictKind::Mismatch => "mismatch".into(),
        Some(x) => format!("{:?}", x.kind),
        None => format!("none {:?}", v.outcome.status),
    }
}

const V: &str = "float v __attribute__((vector_size(8))); (void)v;";

#[test]
fn zz540_cross_nesting_rebinding_is_reported() {
    let cases = [
        format!("void f(){{ typedef int A; typedef int B; [](){{ A x = 0; (void)x; {V} }}(); }}"),
        format!("void f(){{ typedef int A; typedef int B; {V} [](){{ A x = 0; (void)x; }}(); }}"),
        format!("void f(){{ typedef int A; typedef int B; struct C {{ void m(){{ A x = 0; (void)x; {V} }} }}; C{{}}.m(); }}"),
        format!("void f(){{ typedef int A; typedef int B; struct C {{ A m; }}; C c{{}}; (void)c; {V} }}"),
        format!("void f(){{ typedef int A; typedef int B; auto l = [](auto y){{ A x = y; {V} return x; }}; l(1); }}"),
        "void f(){ typedef int A __attribute__((aligned(8))); typedef int B __attribute__((aligned(8))); A x = 0; (void)x; }".to_string(),
        "void f(){ typedef int A __attribute__((aligned(8))); typedef int B __attribute__((aligned(8))); [](){ A x = 0; (void)x; }(); }".to_string(),
        "void f(){ typedef int A __attribute__((aligned(8))); typedef int B __attribute__((aligned(8))); struct C { A m; }; C c{}; (void)c; }".to_string(),
        format!("void f(){{ typedef int A; typedef int B; int a = sizeof(A); (void)a; {V} }}"),
        format!("void f(){{ typedef int A; typedef int B; int a = (A)3; (void)a; {V} }}"),
    ];
    let mut bad = Vec::new();
    for before in &cases {
        let after = before
            .replacen("A x", "B x", 1)
            .replacen("A m;", "B m;", 1)
            .replacen("sizeof(A)", "sizeof(B)", 1)
            .replacen("(A)3", "(B)3", 1);
        assert_ne!(before, &after);
        let k = kind(before, &after);
        if k != "mismatch" {
            bad.push((before.clone(), k));
        }
    }
    assert!(bad.is_empty(), "not reported: {bad:#?}");
}

#[test]
fn zz540_inner_shadow_removed_and_order_swaps() {
    let cases = [
        // removing an inner-block shadow so the use finds the outer alias (same type)
        (
            format!("void f(){{ typedef int A; {{ typedef int A; A x = 0; (void)x; {V} }} }}"),
            format!("void f(){{ typedef int A; {{ A x = 0; (void)x; {V} }} }}"),
        ),
        // a later redeclaration: use names the same entity (expected EQUAL: control)
        (
            format!("void f(){{ typedef int A; typedef int B; A x = 0; (void)x; {V} }}"),
            format!(
                "void f(){{ typedef int A; typedef int B; typedef int A; A x = 0; (void)x; {V} }}"
            ),
        ),
    ];
    for (b, a) in &cases {
        assert_eq!(kind(b, a), "mismatch", "{b} -> {a}");
    }
}
