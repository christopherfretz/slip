//! Review probes for WP-493: reproduce the G and E classes with shapes
//! closer to the corpus than the landed fixtures. Each test prints the
//! verdict, findings, blame and causes, then pins what it saw at the head.

use super::*;

fn migrate_zz(name: &str, stays: &str, source: &str) -> Shard {
    let pre = format!("#include \"stay.h\"\n{}", source.replace('@', "old_root"));
    let post = pre.replace("old_root", "new_root");
    let tree = Tree::new(name, &[("stay.h", stays), ("a.cpp", &pre)]);
    let o = tree.observer_of("a.cpp", &["-fclang-compat=19"]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    let d = declared_of(&tree, rename_ns("new_root", "old_root"), &["stay.h"]);
    let params = tree.params(d);
    write(&tree.post.join("a.cpp"), &post);
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    let v = Shard::from_bytes(&v.to_bytes()).unwrap();
    let uses = &v.rule_use.as_ref().unwrap().uses;
    assert_eq!(uses, &[slip_model::agreement::Use { rule: 0, via: 1, direct: 0, kept_via: 0 }]);
    v
}

fn show(label: &str, v: &Shard) -> String {
    let verdict = v.verdict.as_ref().unwrap();
    let mut s = format!("== {label}: kind {:?} total {}\n", verdict.kind, verdict.total);
    for f in &verdict.findings {
        s += &format!("  finding {:?} {} pre={} post={}\n", f.kind, f.name, f.pre.is_some(), f.post.is_some());
    }
    s += &format!("  blame {:?}\n  causes {:?}\n", v.blame, v.causes);
    s
}

const DECLVAL: &str = "template<class T> T &&declval();\nbool accept(long);\n";

// G as LLVM STLExtras.h hasNItems writes it: forwarding-reference iterators
// and a lambda whose parameter type depends on the template parameter.
const G_LLVM: &str = "
namespace @ {
template<class It, class Pred = bool (*)(const decltype(*declval<It>()) &)>
bool hasN(It &&b, It &&e, unsigned n,
          Pred &&p = [](const decltype(*declval<It>()) &) { return true; }) {
  for (; n && b != e; ++b) if (p(*b)) --n;
  return n == 0;
}
}
bool g(const int *a, const int *e) { return @::hasN(a, e, 1); }
";

// G exactly as the write-up's lambda-default-arg.cpp (non-dependent lambda).
const G_README: &str = "
namespace @ {
template <class It, class Pred = bool (*)(const int &)>
bool hasN(It b, It e, unsigned n,
          Pred &&p = [](const int &) { return true; }) {
  for (; n && b != e; ++b)
    if (p(*b)) --n;
  return n == 0;
}
}
bool g(const int *a) { return @::hasN(a, a + 2, 1); }
";

#[test]
fn zz_wp493_g_llvm_shape() {
    let v = migrate_zz("zzg1", DECLVAL, G_LLVM);
    eprintln!("{}", show("G llvm shape", &v));
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", show("G llvm shape", &v));
}

#[test]
fn zz_wp493_g_readme_shape() {
    let v = migrate_zz("zzg2", DECLVAL, G_README);
    eprintln!("{}", show("G readme shape", &v));
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", show("G readme shape", &v));
}

const E_STAYS: &str = "
template<bool, class T = void> struct enable_if {};
template<class T> struct enable_if<true, T> { using type = T; };
namespace old_root {
template<class E, class = void> struct enabled { static constexpr bool value = false; };
template<class E> struct enabled<E, typename enable_if<(sizeof(E::LARGEST) >= 0)>::type> {
  static constexpr bool value = true;
};
namespace Detail {
template<class E, class = typename enable_if<enabled<E>::value>::type>
E operator|(E l, E r) { return E(int(l) | int(r)); }
}
using Detail::operator|;
}
";

// E as the write-up's bitmask-unwalked-inline.cpp: an unused inline body.
#[test]
fn zz_wp493_e_unused_inline_body() {
    let src = "
namespace @ {
struct S {
  enum Flags { A = 1, B = 2 };
  int bits = 0;
  int mask() const { return bits & (A | B); }
};
}
";
    let v = migrate_zz("zze1", E_STAYS, src);
    eprintln!("{}", show("E unused body", &v));
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", show("E unused body", &v));
}

// E closer to ModuleSummaryIndex.h ValueInfo: members calling members.
#[test]
fn zz_wp493_e_value_info_shape() {
    let src = "
namespace @ {
struct S {
  enum Flags { HaveGV = 1, ReadOnly = 2, WriteOnly = 4 };
  int bits = 0;
  int getInt() const { return bits; }
  unsigned getAccessSpecifier() const { return getInt() & (ReadOnly | WriteOnly); }
  bool isValid() const { unsigned Bad = ReadOnly | WriteOnly; return (getInt() & Bad) != Bad; }
  void setReadOnly() { bits = getInt() | ReadOnly; }
};
}
int use(old_root::S &s) { s.setReadOnly(); return s.isValid(); }
";
    let v = migrate_zz("zze2", E_STAYS, &src.replace("old_root::S", "@::S"));
    eprintln!("{}", show("E value info", &v));
    // Reproduces E's class at the head with no parameter default: the
    // operator's place/no-holder-unit plus its match's outer/unproven.
    e_class(&v);
}

fn e_variant(name: &str, body: &str, user: &str) -> Shard {
    let src = format!("namespace @ {{\nstruct S {{\n  enum Flags {{ HaveGV = 1, ReadOnly = 2, WriteOnly = 4 }};\n  int bits = 0;\n{body}\n}};\n}}\n{user}\n");
    let v = migrate_zz(name, E_STAYS, &src);
    eprintln!("{}", show(name, &v));
    v
}

#[test]
fn zz_wp493_e_variants() {
    // E3: the README member, but called from outside.
    let a = e_variant("zze3", "  int mask() const { return bits & (ReadOnly | WriteOnly); }", "int use(@::S &s) { return s.mask(); }");
    // E4: unused member, the operator in a local's initializer.
    let b = e_variant("zze4", "  bool ok() const { unsigned Bad = ReadOnly | WriteOnly; return (bits & Bad) != Bad; }", "");
    // E5: unused member assigning `bits | ReadOnly` (int | Flags).
    let c = e_variant("zze5", "  void set() { bits = bits | ReadOnly; }", "");
    // E6: a used member calling an unused-from-outside member.
    let e = e_variant("zze6", "  int mask() const { return bits & (ReadOnly | WriteOnly); }\n  int get() const { return mask(); }", "int use(@::S &s) { return s.get(); }");
    eprintln!("E3 {:?} E4 {:?} E5 {:?} E6 {:?}", kind(&a), kind(&b), kind(&c), kind(&e));
    // Only the block-scope variable initializer (ModuleSummaryIndex.h:222
    // `unsigned BadAccessMask = ReadOnly | WriteOnly;`) reproduces E.
    assert_eq!([kind(&a), kind(&c), kind(&e)], [VerdictKind::Verified; 3]);
    e_class(&b);
}

// F as landed: list every finding, since the fixture pins only one of two.
#[test]
fn zz_wp493_f_all_findings() {
    let stays = "
template<class T> T &&declval();
struct Stream { int operator<<(long); };
int pick(...);
template<class T> typename T::bad pick(const T&);
template<class T> auto check(const T& x) { return pick(x); }
namespace old_root {
template<class T> typename decltype(check(declval<T>()))::missing operator<<(Stream &, const T&);
}
";
    let source = "
namespace @ { struct X { operator long() const; }; }
int use(Stream &s, @::X x) { return s << x; }
";
    let v = migrate_zz("zzf", stays, source);
    eprintln!("{}", show("F", &v));
}

fn e_class(v: &Shard) {
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!((verdict.kind, verdict.total), (VerdictKind::Mismatch, 2), "{}", show("E", v));
    let b = v.blame.as_ref().unwrap();
    let mut reasons: Vec<&str> =
        b.reasons.iter().map(|r| b.names[usize::try_from(r.name).unwrap()].as_str()).collect();
    reasons.sort_unstable();
    assert_eq!(reasons, ["outer/unproven", "place/no-holder-unit"]);
    assert!(verdict.findings.iter().any(|f| f.name.contains("Detail::operator|") && f.post.is_none()));
    assert!(verdict.findings.iter().any(|f| f.name.contains("the match of old_root::enabled") && f.post.is_none()));
    assert_eq!(b.attempts.len(), 1);
    assert!(b.attempts[0].outer.is_some() && b.attempts[0].holder.is_none());
}
