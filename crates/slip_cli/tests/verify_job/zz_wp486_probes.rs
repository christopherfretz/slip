//! Review probes: a deferred default whose resolution the edit changes
//! through argument-dependent lookup at the point of instantiation, while
//! the pattern's written default and its definition-context lookup stay
//! equal. Only uses that do not call the function decide whether the
//! default is instantiated.
use super::{
    KeyKind, Parent, Rule, Shard, Status, Tree, VerdictKind, declared_of, kind, rename_ns, write,
};

fn rename(name: &str, pre: &str, post: &str) -> Shard {
    let pre = format!("extern \"C\" int old(int x) {{ return x; }}\n{pre}\n");
    let post = format!("extern \"C\" int fresh(int x) {{ return x; }}\n{post}\n");
    let tree = Tree::new(name, &[("a.cpp", &pre)]);
    let o = tree.observer();
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{name}: {:?}", m.outcome);
    write(&tree.post.join("a.cpp"), &post);
    let rule = Rule {
        kind: KeyKind::Function,
        parent: Parent::CLinkage,
        to_parent: Parent::CLinkage,
        ..rename_ns("fresh", "old")
    };
    let params = tree.params(declared_of(&tree, rule, &[]));
    tree.verify_with(&o, &params).unwrap()
}

/// `M::fresh(long)` hides the global name at the definition; the rename
/// adds `::fresh(int)`, which ADL on the global `A` finds at the point of
/// instantiation, and which is a better match and not `noexcept`.
/// Clang 19: `noexcept(M::f(A{}))` is true before and false after.
const NX: &str = "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  template<class T> long f(T, long b = fresh(T{})) noexcept { return b; }
  template<> long f<A>(A, long b) noexcept { return b; }
}";

/// Same, with `M::fresh(int)`: the rename makes the default ambiguous.
const AMB: &str = "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(int) noexcept;
  template<class T> long f(T, long b = fresh(T{})) noexcept { return b; }
  template<> long f<A>(A, long b) noexcept { return b; }
}";

fn report(name: &str, source: &str) -> (Status, Option<VerdictKind>, bool) {
    let v = rename(name, source, source);
    let k = v.verdict.as_ref().map(|_| kind(&v));
    let tier = v.by_outcome.is_some();
    eprintln!(
        "PROBE {name}: status {:?} errors {} message {:?} kind {k:?} by_outcome {tier} causes {:?}",
        v.outcome.status, v.outcome.errors, v.outcome.message, v.causes
    );
    if let Some(verdict) = &v.verdict {
        for f in &verdict.findings {
            eprintln!("PROBE {name}:   {:?} {} same={}", f.kind, f.name, f.pre == f.post);
        }
    }
    (v.outcome.status, k, tier)
}

fn not_accepted(name: &str, source: &str) {
    let (status, k, tier) = report(name, source);
    assert!(
        status != Status::Ok || (k == Some(VerdictKind::Mismatch) && !tier),
        "{name}: accepted ({status:?}, {k:?}, by_outcome {tier}); clang gives a different program"
    );
}

#[test]
fn zz_wp486_unused_adl_default_no_use() {
    // Control: nothing uses the default; clang's program is the same.
    let _ = report("adl-unused", NX);
}

#[test]
fn zz_wp486_evaluated_call_with_adl_change() {
    not_accepted("adl-call", &format!("{NX}\nlong use() {{ return M::f(A{{}}); }}"));
}

#[test]
fn zz_wp486_noexcept_operand_with_adl_change() {
    not_accepted("adl-noexcept", &format!("{NX}\nint use() {{ return noexcept(M::f(A{{}})); }}"));
}

#[test]
fn zz_wp486_noexcept_specifier_with_adl_change() {
    not_accepted(
        "adl-noexcept-spec",
        &format!(
            "{NX}\nvoid g() noexcept(noexcept(M::f(A{{}}))) {{}}\nint use() {{ return noexcept(g()); }}"
        ),
    );
}

#[test]
fn zz_wp486_nsdmi_with_adl_change() {
    not_accepted("adl-nsdmi", &format!("{NX}\nstruct B {{ long x = M::f(A{{}}); }};"));
}

#[test]
fn zz_wp486_decltype_operand_with_adl_change() {
    not_accepted(
        "adl-decltype",
        &format!(
            "{NX}\nusing R = decltype(M::f(A{{}}));\nint use() {{ return noexcept(M::f(A{{}})); }}"
        ),
    );
}

#[test]
fn zz_wp486_sizeof_operand_ambiguous_default() {
    // Clang 19 rejects the post-image: call to 'fresh' is ambiguous.
    not_accepted(
        "amb-sizeof",
        &format!("{AMB}\nunsigned long use() {{ return sizeof(M::f(A{{}})); }}"),
    );
}

#[test]
fn zz_wp486_requires_operand_ambiguous_default() {
    not_accepted(
        "amb-requires",
        &format!(
            "{AMB}\nconstexpr bool k = requires {{ M::f(A{{}}); }};\nint use() {{ return k; }}"
        ),
    );
}

/// The specialisation is declared, used, then defined: the use's default
/// lands on one redeclaration while the definition is another.
const REDECL: &str = "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  template<class T> long f(T, long b = fresh(T{})) noexcept;
  template<> long f<A>(A, long b) noexcept;
}
long use() { return M::f(A{}); }
template<> long M::f<A>(A, long b) noexcept { return b; }";

#[test]
fn zz_wp486_use_between_redeclarations_with_adl_change() {
    not_accepted("adl-redecl", REDECL);
}

#[test]
fn zz_wp486_noexcept_between_redeclarations_with_adl_change() {
    not_accepted(
        "adl-redecl-noexcept",
        &REDECL.replace("return M::f(A{});", "return noexcept(M::f(A{}));"),
    );
}
