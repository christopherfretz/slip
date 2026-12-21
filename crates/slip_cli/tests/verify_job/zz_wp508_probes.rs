//! Review probes for the inherited pending-default operand rule.
use super::default_arguments::rename;
use super::{FindingKind, KeyKind, Rule, Shard, Status, Tree, VerdictKind, declared_of, kind, rename_ns, write};

fn show(v: &Shard) -> String {
    let f: Vec<_> = v
        .verdict
        .as_ref()
        .map(|v| v.findings.iter().map(|f| (f.kind, f.name.clone(), f.pre == f.post)).collect())
        .unwrap_or_default();
    format!("kind {:?} status {:?} by_outcome {:?} causes {:?} findings {f:?}", kind(v), v.outcome.status, v.by_outcome, v.causes)
}

/// A default read only by an `enable_if` attribute. Clang 19 instantiates
/// it: before the rename `fresh(T{})` is `M::fresh(long)` (char, x == 1,
/// the template wins, 1); after it ADL finds `::fresh(int)` (x == 4, the
/// candidate is disabled, 2). Kiln leaves `x` pending on both sides.
const ENABLE_IF: &str = "struct PM { operator int() const; };
namespace M {
  char fresh(long);
  template<class T> struct id { using type = int; };
  template<class T> typename id<T>::type f(T, int x = sizeof(fresh(T{})))
      __attribute__((enable_if(x == 1, \"\"))) { return 1; }
  inline int f(...) { return 2; }
}
int use() { return M::f(PM{}); }";

#[test]
fn zz_wp508_enable_if_read_default_changes_clang_selection() {
    let v = rename("zz-enable-if", ENABLE_IF, ENABLE_IF);
    eprintln!("{}", show(&v));
    // Clang 19 returns 1 from use() before the rename and 2 after it.
    assert_ne!(kind(&v), VerdictKind::Verified, "verified: {}", show(&v));
    assert!(v.by_outcome.is_none(), "accepted by outcome: {}", show(&v));
}

#[test]
fn zz_wp508_enable_if_without_operand_unit() {
    let s = ENABLE_IF.replace("typename id<T>::type f", "int f");
    let v = rename("zz-enable-if-plain", &s, &s);
    eprintln!("{}", show(&v));
    // Clang 19 returns 1 from use() before the rename and 2 after it.
    assert_ne!(kind(&v), VerdictKind::Verified, "verified: {}", show(&v));
    assert!(v.by_outcome.is_none(), "accepted by outcome: {}", show(&v));
}

/// Positive control: a correct alias rename read by the SFINAE return
/// type of the primary and by the specialisation must stay accepted.
#[test]
fn zz_wp508_consistent_alias_rename_in_the_return_type_is_accepted() {
    let s = "struct PM { operator int() const; };
namespace M {
  template<class T> struct cond { static constexpr bool value = true; };
  template<bool, class T> struct enable_if {};
  template<class T> struct enable_if<true, T> { using type = T; };
  template<bool B, class T> using enable_if_t = typename enable_if<B, T>::type;
  template<class T> enable_if_t< cond<T>::value, Before> make(T&&, bool a = true, bool b = false);
  template<class T> enable_if_t<!cond<T>::value, Before> make(T&&, bool a = false, bool b = false);
  template<> inline Before make<PM>(PM&&, bool a, bool b) { return 2*a+b; }
}";
    let pre = format!("using Before = int;\n{s}");
    let tree = Tree::new("zz-alias-ok", &[("a.cpp", &pre)]);
    let o = tree.observer();
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    write(&tree.post.join("a.cpp"), &pre.replace("Before", "After"));
    let rule = Rule { kind: KeyKind::Alias, ..rename_ns("After", "Before") };
    let params = tree.params(declared_of(&tree, rule, &[]));
    let v = tree.verify_with(&o, &params).unwrap();
    eprintln!("{}", show(&v));
    let findings = v.verdict.as_ref().map(|v| v.findings.len()).unwrap_or(0);
    assert!(findings == 0 || v.by_outcome.is_some(), "{}", show(&v));
    let _ = FindingKind::Indeterminate;
}
