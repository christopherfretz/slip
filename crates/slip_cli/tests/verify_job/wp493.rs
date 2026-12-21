//! WP-493. Compare the roots under the migration rule, keeping the
//! candidates in the original namespace. Each twin makes the candidate
//! matter. Check both the evidence and the selection it can affect.

use super::*;
use FindingKind::{Changed, DerivedChanged};
use slip_model::keys::Key;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile, OverlaySpan};
use slip_model::verdict::{AttemptBlame, Finding, OneSidedSide};

#[path = "wp494.rs"]
mod wp494;

const ENABLE: &str = "
template<bool, class T = void> struct enable_if {};
template<class T> struct enable_if<true, T> { using type = T; };
";

fn migrate(name: &str, stays: &str, source: &str) -> Shard {
    let pre = format!("#include \"stay.h\"\n{}", source.replace('@', "old_root"));
    let post = pre.replace("old_root", "new_root").replace("CHECK(f())", "CHECK(::old_root::f())");
    let tree = Tree::new(name, &[("stay.h", stays), ("a.cpp", &pre)]);
    let o = tree.observer_of("a.cpp", &["-fclang-compat=19"]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    let d = declared_of(&tree, rename_ns("new_root", "old_root"), &["stay.h"]);
    let mut params = tree.params(d);
    if pre.contains("CHECK(f())") {
        params.image = stringized(&tree, &pre, &post);
    } else {
        write(&tree.post.join("a.cpp"), &post);
    }
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    assert_eq!(v.verdict.as_ref().unwrap().rules, params.declared.rules_id());
    let v = Shard::from_bytes(&v.to_bytes()).unwrap();
    let uses = &v.rule_use.as_ref().unwrap().uses;
    assert_eq!(uses, &[slip_model::agreement::Use { rule: 0, via: 1, direct: 0, kept_via: 0 }]);
    if pre.contains("CHECK(f())") {
        let held = &v.spellings.as_ref().unwrap().held;
        assert_eq!(held, &[slip_model::spellings::Span { first: 0, count: 1 }]);
    }
    v
}

fn refused(v: &Shard) {
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    assert!(v.by_outcome.is_none());
}

// Check the field on the specific differing outcome, including its image sides.
fn row<'a>(v: &'a Shard, kind: FindingKind, name: &str, field: &str) -> &'a Finding {
    let list = &v.verdict.as_ref().unwrap().findings;
    let i = list
        .iter()
        .position(|f| f.kind == kind && f.name == name)
        .unwrap_or_else(|| panic!("missing {kind:?} {name}: {list:?}"));
    let b = v.blame.as_ref().unwrap();
    let lookup = |rows: &[slip_model::verdict::FindingName]| {
        rows.iter()
            .find(|e| e.finding == i as u64)
            .map(|e| b.names[usize::try_from(e.name).unwrap()].as_str())
    };
    assert_eq!(lookup(&b.fields), Some(field), "{name}");
    assert!(b.reasons.is_empty());
    let f = &list[i];
    assert_ne!(f.pre, f.post);
    assert_eq!(f.pre.is_some() && f.post.is_some(), field != "no_pair");
    f
}

fn one_side(v: &Shard, side: OneSidedSide, name: &str) -> Digest {
    let rows = &v.one_sided_derived.as_ref().unwrap().entries;
    rows.iter()
        .find(|e| e.side == side && e.name == name)
        .unwrap_or_else(|| panic!("missing {side:?} {name}: {rows:?}"))
        .key
}

// The roster includes all unplaced keys from both images. They are
// counted separately and must never satisfy a check for differing evidence.
fn evidence(v: &Shard) -> Vec<&AttemptBlame> {
    let b = v.blame.as_ref().expect("missing substitution records");
    let rows: Vec<_> = b.attempts.iter().filter(|a| a.unplaced.is_none()).collect();
    assert!(!rows.is_empty(), "{b:?}");
    rows
}

fn by_outcome(v: &Shard) {
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    let section = v.by_outcome.as_ref().expect("missing outcome tier");
    assert_eq!(section.keys, verdict.total);
    assert!(!evidence(v).is_empty());
}

// The string claim has to cover the qualified name for G-str. A bare tree
// pair would also report the changed text of t().
fn stringized(tree: &Tree, pre: &str, post: &str) -> Image {
    let old =
        Key { parent: Parent::Root, kind: KeyKind::Namespace, name: ident("old_root"), disc: None };
    let f = Key {
        parent: Parent::Unit(old.id()),
        kind: KeyKind::Variable,
        name: ident("f"),
        disc: None,
    };
    let span = |a: &str, b: &str| {
        let pre_lo = pre.find(a).unwrap() as u64;
        let post_lo = post.find(b).unwrap() as u64;
        OverlaySpan {
            pre_lo,
            pre_hi: pre_lo + a.len() as u64,
            post_lo,
            post_hi: post_lo + b.len() as u64,
        }
    };
    let call = span("f", "::old_root::f");
    let content = |s: &str| Content {
        size: s.len() as u64,
        content: slip_model::hash::content_digest(s.as_bytes()),
    };
    let overlay = Overlay {
        edits: Digest([1; 32]),
        files: vec![OverlayFile {
            path: bytes(&tree.subject.join("a.cpp")),
            pre: content(pre),
            post: content(post),
            spans: vec![span("old_root", "new_root"), call],
        }],
        spellings: vec![Obligation { file: 0, lo: call.post_lo, hi: call.post_hi, key: f.id() }],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    overlay.validate().unwrap();
    tree.store.publish_blob(post.as_bytes()).unwrap();
    let id =
        tree.store.publish_object(slip_exec::store::Object::Overlay, &overlay.to_bytes()).unwrap();
    Image::overlay(id, overlay.into())
}

#[test]
fn wp493_b_lost_adl_under_print_value() {
    let stays = format!(
        "{ENABLE}
struct Stream {{}};
template<class T> auto printable(const T &t) {{ return t; }}
namespace old_root {{
template<class O, class T>
typename enable_if<sizeof(T) == 0, O&&>::type operator<<(O &&, const T &);
}}
"
    );
    let source = "
namespace @ { struct X {}; }
struct Printer {
  template<class T>
  static auto PrintValue(const T &v, Stream *os) -> decltype((void)(*os << printable(v))) { *os << v; }
  static void PrintValue(...) {}
};
void use(Stream &o) { Printer::PrintValue(@::X{}, &o); }
";
    // The lost ADL candidate changes evidence. Both calls select the ellipsis.
    let v = migrate("b", &stays, source);
    by_outcome(&v);
    let rows = evidence(&v);
    let print = rows
        .iter()
        .find(|r| r.pre && r.diagnostic.as_deref() == Some("sema_invalid_operands"))
        .unwrap();
    assert!(rows.iter().any(|r| !r.pre && r.key == print.key));
    let owner = format!("Attempt outer {}", print.key);
    let lost =
        rows.iter().find(|r| r.pre && r.kind == "Deduction" && r.places.contains(&owner)).unwrap();
    assert!(rows.iter().all(|r| r.pre || r.key != lost.key));
    // The operator now enables PrintValue<X> pre, leaving only the
    // ellipsis post. The caller's own unit catches that selection change.
    let w = migrate("bw", &stays.replace("== 0", "!= 0"), source);
    refused(&w);
    row(&w, Changed, "use(Stream &)", "ExprWithCleanups");
    one_side(
        &w,
        OneSidedSide::Pre,
        "Printer::PrintValue<old_root::X>(const old_root::X &, Stream *)",
    );
}

#[test]
fn wp493_d_stringized_bound_in_a_lambda() {
    let stays = format!(
        "{ENABLE}
namespace old_root {{
struct sink {{ sink &operator<<(const volatile char *); }};
template<class O, class T>
typename enable_if<sizeof(T) == 0, O&&>::type operator<<(O &&, const T &);
extern int (*f)();
}}
#define CHECK(x) do {{ old_root::sink s; if (x) s << #x \": failed\"; }} while (0)
"
    );
    let source = "
namespace @ {
void t() { auto l = [] { CHECK(f()); }; l(); }
}
";
    // The failed deductions use different array bounds. G-str still
    // accepts the changed spelling and both calls use the member.
    let v = migrate("d", &stays, source);
    by_outcome(&v);
    let rows = evidence(&v);
    let a = rows.iter().find(|a| a.pre && a.kind == "Deduction").unwrap();
    let b = rows.iter().find(|a| !a.pre && a.kind == "Deduction").unwrap();
    assert_ne!(a.key, b.key);
    // At 24 the template beats the pointer conversion only post.
    let w = migrate("dw", &stays.replace("== 0", "== 24"), source);
    refused(&w);
    row(&w, Changed, "old_root::t()", "ImplicitCastExpr");
    one_side(
        &w,
        OneSidedSide::Post,
        "old_root::operator<<<old_root::sink &, char[24]>(old_root::sink &, const char (&)[24])",
    );
}

#[test]
fn wp493_e_bitmask_in_inline_member_local() {
    let source = "
namespace @ {
struct S {
  enum Flags { HaveGV = 1, ReadOnly = 2, WriteOnly = 4 };
  int bits = 0;
  bool isValidAccessSpecifier() const {
    unsigned BadAccessMask = ReadOnly | WriteOnly;
    return (bits & BadAccessMask) != BadAccessMask;
  }
};
}
";
    // Like ValueInfo in ModuleSummaryIndex.h, the operator occurs in a
    // local initializer. The unused member has a unit, but the local
    // leaves the failed deduction without a holder unit.
    bitmask("e", source, "old_root::S::isValidAccessSpecifier() const", "CXXOperatorCallExpr");
}

#[test]
fn wp493_e_bitmask_in_inline_member_default() {
    // A separate holder shape with the same two failed attempts.
    let source = "
namespace @ {
struct S {
  enum Flags { A = 1, B = 2 };
  int mask(int i = A | B) const { return i; }
};
}
";
    bitmask("e-default", source, "old_root::S::mask(int) const", "ImplicitCastExpr");
}

fn bitmask(name: &str, source: &str, member: &str, field: &str) {
    let stays = format!(
        "{ENABLE}
namespace old_root {{
template<class E, class = void> struct enabled {{ static constexpr bool value = false; }};
template<class E> struct enabled<E, typename enable_if<(sizeof(E::LARGEST) >= 0)>::type> {{
  static constexpr bool value = true;
}};
namespace Detail {{
template<class E, class = typename enable_if<enabled<E>::value>::type>
E operator|(E l, E r) {{ return E(int(l) | int(r)); }}
}}
using Detail::operator|;
}}
"
    );
    // The built-in wins even with the two extra pre-image attempts.
    let v = migrate(name, &stays, source);
    by_outcome(&v);
    let rows = evidence(&v);
    for kind in ["Deduction", "PartialMatch"] {
        assert!(rows.iter().any(|r| r.pre && r.kind == kind), "{rows:?}");
    }
    // Enabling the operator selects it pre and the built-in post.
    let twin = source.replace("enum Flags {", "enum Flags { LARGEST = 4,");
    let w = migrate(&format!("{name}w"), &stays, &twin);
    refused(&w);
    row(&w, Changed, member, field);
    one_side(
        &w,
        OneSidedSide::Pre,
        "old_root::Detail::operator|<old_root::S::Flags, void>(old_root::S::Flags, old_root::S::Flags)",
    );
}

#[test]
fn wp493_f_one_sided_holder() {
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
    // The helper instantiated to deduce the return type remains one-sided.
    let v = migrate("f", stays, source);
    by_outcome(&v);
    let rows = evidence(&v);
    assert!(rows.iter().any(|r| r.pre
        && r.kind == "Deduction"
        && r.diagnostic.as_deref() == Some("sema_typename_nested_not_found")));
    let holder = one_side(&v, OneSidedSide::Pre, "check<old_root::X>(const old_root::X &)");
    assert!(v.verdict.as_ref().unwrap().findings.iter().all(|f| f.key != Some(holder)));
    // A valid return type selects the template pre and the member post.
    let w = migrate(
        "fw",
        &stays.replace("typename decltype", "decltype").replace("::missing", ""),
        source,
    );
    refused(&w);
    row(&w, Changed, "use(Stream &, old_root::X)", "ImplicitCastExpr");
    one_side(
        &w,
        OneSidedSide::Pre,
        "old_root::operator<<<old_root::X>(Stream &, const old_root::X &)",
    );
}

#[test]
fn wp493_g_used_default_lambda() {
    let stays = "bool accept(long);\n";
    let source = "
namespace @ {
template<class It, class Pred = bool (*)(const int &)>
bool hasN(It b, It e, unsigned n, Pred &&p = [](const int &i) { return accept(i); }) {
  for (; n && b != e; ++b) if (p(*b)) --n;
  return n == 0;
}
}
bool g(const int *a) { return @::hasN(a, a + 2, 1); }
";
    // WP-475 already numbers the used default's closure. The original
    // undeclared_local refusal is gone. Keep the positive control.
    let v = migrate("g", stays, source);
    assert_eq!(kind(&v), VerdictKind::Verified);
    assert!(v.causes.is_none());
    // The instantiated lambda selects accept(int) only before the move.
    let w = migrate("gw", &format!("{stays}namespace old_root {{ bool accept(int); }}\n"), source);
    refused(&w);
    row(
        &w,
        DerivedChanged,
        "old_root::hasN<const int *, bool (*)(const int &)>(const int *, const int *, unsigned int, bool (*&&)(const int &))::<default_argument 3>",
        "ImplicitCastExpr",
    );
}

#[test]
fn wp493_h_partial_match_with_incomplete_places() {
    let stays = format!(
        "{ENABLE}
template<class T> T &&declval();
struct Stream {{}};
namespace old_root {{
template<class T> typename enable_if<sizeof(T) == 0, void>::type operator<<(Stream &, T);
}}
"
    );
    let source = "
namespace @ { struct X {}; }
template<class T, class = void> struct Switch { static constexpr int n = 0; };
template<class T> struct Switch<T, decltype(declval<Stream &>() << declval<T>())> {
  static constexpr int n = 1;
};
int f() { return Switch<@::X>::n; }
";
    // Equal partial outcomes cannot clear an incomplete selection place.
    let v = migrate("h", &stays, source);
    refused(&v);
    let blame = v.blame.as_ref().unwrap();
    let [reason] = blame.reasons.as_slice() else { panic!("{blame:?}") };
    assert_eq!(
        blame.names[usize::try_from(reason.name).unwrap()],
        "place/incomplete UnrecordedSelection"
    );
    let field = blame.fields.iter().find(|f| f.finding == reason.finding).unwrap();
    assert_eq!(blame.names[usize::try_from(field.name).unwrap()], "edges");
    let partial = &v.verdict.as_ref().unwrap().findings[usize::try_from(reason.finding).unwrap()];
    assert_eq!(partial.kind, DerivedChanged);
    assert_ne!(partial.pre, partial.post);
    for pre in [false, true] {
        assert!(blame.attempts.iter().any(|r| r.pre == pre
            && Some(r.key) == partial.key
            && r.kind == "PartialMatch"
            && r.unplaced.as_deref() == Some("UnrecordedSelection")
            && r.place_refused));
    }
    assert!(evidence(&v).iter().any(|r| r.pre && r.kind == "Deduction"));
    let name = "bindings in the match of Switch<type-parameter-0-0, decltype(declval<Stream &>() << declval<T>())> for <old_root::X, void>";
    assert_eq!(partial.name, name);
    // Enabling the pre-image operator makes the partial win there.
    let w = migrate("hw", &stays.replace("== 0", "!= 0"), source);
    refused(&w);
    row(&w, DerivedChanged, name, "head");
    row(&w, DerivedChanged, "Switch<old_root::X, void>::<definition>", "resolved");
    row(&w, DerivedChanged, "Switch<old_root::X, void>::n::<definition>", "IntegerLiteral");
}

#[path = "zz_review332.rs"]
mod zz_review332;
