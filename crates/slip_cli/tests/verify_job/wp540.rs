//! WP-540, digest §§2.4 and 4.3. A folded slot makes every written type name visible. A real
//! binding change must survive comparison, even between identical types.
use super::{FindingKind, Status, Tree, VerdictKind, write};

fn changed(before: &str, after: &str, expected: FindingKind) {
    let tree = Tree::new("wp540-change", &[("a.cpp", before)]);
    let o = tree.observer();
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{before}: {:?}", m.outcome);
    write(&tree.post.join("a.cpp"), after);
    let v = tree.verify(&o);
    assert_eq!(v.outcome.status, Status::Ok, "{after}: {:?}", v.outcome);
    let verdict = v.verdict.unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{before} -> {after}: {verdict:?}");
    assert!(
        verdict.findings.iter().any(|f| {
            f.kind == expected
                && f.pre.is_some()
                && f.post.is_some()
                && f.pre != f.post
                && if expected == FindingKind::DerivedChanged {
                    f.name.ends_with("::<operands>")
                } else {
                    f.name == "f()"
                }
        }),
        "{before} -> {after}: {verdict:?}"
    );
    assert!(
        verdict
            .findings
            .iter()
            .all(|f| matches!(f.kind, FindingKind::Changed | FindingKind::DerivedChanged)),
        "{before} -> {after}: {verdict:?}"
    );
}

const VECTOR: &str = "float v __attribute__((vector_size(8)));";
const BIT_INT: &str = "_BitInt(8) v = 0;";

#[test]
fn wp540_switch_between_distinct_local_types_changes_the_use() {
    for aliases in [
        "typedef float A __attribute__((vector_size(8))); typedef int B __attribute__((vector_size(8)));",
        "typedef _BitInt(8) A; typedef unsigned _BitInt(8) B;",
    ] {
        let src = format!("void f() {{ {aliases} A b; }}");
        changed(&src, &src.replace("A b", "B b"), FindingKind::Changed);
    }
}

#[test]
fn wp540_local_alias_definition_and_width_are_compared() {
    // No use can reveal this change. The declaration itself must do so.
    changed("void f(){ using I = int; }", "void f(){ using I = long; }", FindingKind::Changed);
    for (pre, post) in [
        (
            "typedef float A __attribute__((vector_size(8)));",
            "typedef int A __attribute__((vector_size(8)));",
        ),
        (
            "typedef float A __attribute__((vector_size(8)));",
            "typedef float A __attribute__((vector_size(16)));",
        ),
        ("typedef _BitInt(8) A;", "typedef _BitInt(16) A;"),
        ("typedef _BitInt(8) A;", "typedef unsigned _BitInt(8) A;"),
        (
            "typedef int A __attribute__((aligned(8)));",
            "typedef int A __attribute__((aligned(16)));",
        ),
    ] {
        let src = format!("void f() {{ {pre} A b; }}");
        changed(&src, &src.replace(pre, post), FindingKind::Changed);
    }
}

#[test]
fn wp540_local_alias_target_and_shadow_are_compared() {
    for fold in [VECTOR, BIT_INT] {
        let src = format!(
            "namespace llvm {{struct U {{}}; struct V {{}};}} void f() {{typedef llvm::U I; I *p; {fold}}}"
        );
        changed(&src, &src.replace("llvm::U", "llvm::V"), FindingKind::Changed);
        let src = format!("typedef int I; void f() {{typedef int I; I b; {fold}}}");
        changed(&src, &src.replace("{typedef int I;", "{"), FindingKind::Changed);
    }
}

// The use has the same canonical type in both images. Only the site-9
// entry distinguishes the two declarations. An omitted row cannot pass.
#[test]
fn wp540_same_type_rebinding_changes_the_operand_unit() {
    for fold in [VECTOR, BIT_INT] {
        for body in [
            "typedef int A; typedef int B; A x;",
            "using A = int; using B = int; A *x;",
            "typedef int I; typedef I A; typedef I B; A *x;",
        ] {
            let src = format!("void f() {{ {fold} {body} }}");
            changed(
                &src,
                &src.replace(" A x", " B x").replace(" A *x", " B *x"),
                FindingKind::DerivedChanged,
            );
        }
    }
}

#[test]
fn wp540_rebinding_inside_nested_and_templated_bodies_is_compared() {
    for src in [
        "void f() { [](){ typedef int A; typedef int B; A x; @ }(); }",
        "void f() { struct C { void m(){ typedef int A; typedef int B; A x; @ } }; C{}.m(); }",
        "template<class T> void f(){ typedef T A; typedef T B; A x; @ }",
        "template<class T> void f(){ typedef T A; typedef T B; A x; @ } void g(){f<int>();}",
    ] {
        let before = src.replace('@', VECTOR);
        changed(&before, &before.replace("A x", "B x"), FindingKind::DerivedChanged);
    }
}

#[test]
fn wp540_same_type_rebinding_with_redeclared_block_typedef_changes_the_operand_unit() {
    for fold in [VECTOR, BIT_INT] {
        let before = format!(
            "void f() {{ {fold} typedef int A; typedef int A; typedef int B; typedef int B; A x; }}"
        );
        changed(&before, &before.replace(" A x;", " B x;"), FindingKind::DerivedChanged);
    }
}

// Known limit: an aligned block-scope typedef of `f` named inside a generic
// lambda's specialisation belongs to `f`'s unit, not the derived unit, so the
// derived unit stays fail-closed (`unaccounted key/local`).
#[test]
fn wp540_aligned_alias_in_generic_lambda_specialisation_is_derived_indeterminate_key_local() {
    let src = "void f(){ typedef int I __attribute__((aligned(8))); \
               auto l = [](auto y){ I a = y; return a; }; l(1); }\n";
    let tree = Tree::new("wp540-aligned-generic-key-local", &[("a.cpp", src)]);
    let o = tree.observer();
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    let v = tree.verify(&o);
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    let verdict = v.verdict.unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    let finding_idx = verdict
        .findings
        .iter()
        .position(|f| {
            f.kind == FindingKind::DerivedIndeterminate
                && f.name == "f()::local(0)::operator()<int>(int) const::<definition>"
        })
        .unwrap_or_else(|| panic!("expected derived_indeterminate finding: {verdict:?}"));
    let causes = v.causes.expect("causes section");
    assert!(
        causes.findings.iter().any(|fc| {
            fc.finding == finding_idx as u64
                && causes.names.get(fc.cause as usize).is_some_and(|c| c.contains("key/local"))
        }),
        "expected key/local cause on finding {finding_idx}: {causes:?}"
    );
}
