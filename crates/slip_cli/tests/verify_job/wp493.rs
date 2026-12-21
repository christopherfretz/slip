//! WP-493. Compare the roots under the migration rule, keeping the
//! candidates in the original namespace. Each twin makes the candidate
//! matter. Keep its selection check when flipping the harmless case.

use super::*;
use FindingKind::{Changed, DerivedChanged, DerivedIndeterminate};
use slip_model::keys::Key;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile, OverlaySpan};
use slip_model::verdict::{AttemptBlame, Finding, OneSidedSide};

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

fn refused(v: &Shard, total: u64) {
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    assert_eq!(verdict.total, total, "{verdict:?}");
    assert!(v.by_outcome.is_none());
}

// Check each record and its own blame. The reason of another finding
// in the same shard must never satisfy the check.
fn row<'a>(
    v: &'a Shard,
    kind: FindingKind,
    name: &str,
    field: &str,
    reason: Option<&str>,
) -> &'a Finding {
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
    assert_eq!(lookup(&b.reasons), reason, "{name}");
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

fn outer(v: &Shard, inner: &Finding, outer: &Finding) {
    let i = v.verdict.as_ref().unwrap().findings.iter().position(|f| f == inner).unwrap();
    assert_eq!(
        v.blame.as_ref().unwrap().attempts,
        [AttemptBlame { finding: i as u64, holder: None, outer: outer.key }]
    );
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
    // Printable's deduced return leaves PrintValue unaccounted. The
    // ellipsis wins twice, but losing the ADL attempt changes the outer
    // evidence, blocking R4 and then the inner proof.
    let v = migrate("b", &stays, source);
    refused(&v, 2);
    let inner = row(
        &v,
        DerivedChanged,
        "bindings in deduction of template <class, class> typename enable_if<sizeof(T) == 0, type-parameter-0-0 &&>::type old_root::operator<<(type-parameter-0-0 &&, const type-parameter-0-1 &)<Stream &, old_root::X>",
        "no_pair",
        Some("outer/unproven"),
    );
    assert!(inner.post.is_none());
    let print = &v.verdict.as_ref().unwrap().findings[1];
    assert_eq!(print.kind, DerivedIndeterminate);
    assert_eq!(
        print.name,
        "bindings in deduction of template <class> decltype((void)(*os << printable(v))) Printer::PrintValue(const type-parameter-0-0 &, Stream *)<old_root::X>"
    );
    assert!(print.pre.is_some() && print.post.is_some() && print.pre != print.post);
    outer(&v, inner, print);
    let causes = v.causes.as_ref().unwrap();
    assert_eq!(causes.names, ["unaccounted substitution/unaccounted"]);
    assert!(causes.not_waived.iter().any(|n| n.rule == "r4"
        && n.kind == "deduction"
        && n.cause == causes.names[0]
        && n.keys == 1));

    // The operator now enables PrintValue<X> pre, leaving only the
    // ellipsis post. The caller's own unit catches that selection change.
    let w = migrate("bw", &stays.replace("== 0", "!= 0"), source);
    refused(&w, 2);
    row(&w, Changed, "use(Stream &)", "ExprWithCleanups", None);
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
    // G-str accepts the enclosing function. The lambda has no separate
    // holder unit for either deduction of the array bound.
    let v = migrate("d", &stays, source);
    refused(&v, 2);
    for (n, pre) in [(12, true), (24, false)] {
        let f = row(
            &v,
            DerivedChanged,
            &format!(
                "bindings in deduction of template <class, class> typename enable_if<sizeof(T) == 0, type-parameter-0-0 &&>::type old_root::operator<<(type-parameter-0-0 &&, const type-parameter-0-1 &)<old_root::sink &, char[{n}]>"
            ),
            "no_pair",
            Some("place/no-holder-unit"),
        );
        assert_eq!(f.pre.is_some(), pre);
    }
    assert!(v.blame.as_ref().unwrap().attempts.is_empty());
    // At 24 the template beats the pointer conversion only post.
    let w = migrate("dw", &stays.replace("== 0", "== 24"), source);
    refused(&w, 2);
    row(&w, Changed, "old_root::t()", "ImplicitCastExpr", None);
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
    let v = migrate(name, &stays, source);
    refused(&v, 2);
    let op = row(
        &v,
        DerivedChanged,
        "bindings in deduction of template <class, class> type-parameter-0-0 old_root::Detail::operator|(type-parameter-0-0, type-parameter-0-0)<old_root::S::Flags>",
        "no_pair",
        Some("place/no-holder-unit"),
    );
    let partial = row(
        &v,
        DerivedChanged,
        "bindings in the match of old_root::enabled<type-parameter-0-0, typename enable_if<(sizeof (E::LARGEST) >= 0), void>::type> for <old_root::S::Flags, void>",
        "no_pair",
        Some("outer/unproven"),
    );
    assert!(op.post.is_none() && partial.post.is_none());
    outer(&v, partial, op);
    // Enabling the operator selects it pre and the built-in post.
    let twin = source.replace("enum Flags {", "enum Flags { LARGEST = 4,");
    let w = migrate(&format!("{name}w"), &stays, &twin);
    refused(&w, 1);
    row(&w, Changed, member, field, None);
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
    // Deducing check<X>'s return while trying operator<< instantiates
    // the holder only pre. It is counted one-sided, with no finding.
    let v = migrate("f", stays, source);
    refused(&v, 2);
    let pick = row(
        &v,
        DerivedChanged,
        "bindings in deduction of template <class> typename type-parameter-0-0::bad pick(const type-parameter-0-0 &)<old_root::X>",
        "no_pair",
        Some("holder/differs"),
    );
    assert!(pick.post.is_none());
    let op = &v.verdict.as_ref().unwrap().findings[1];
    assert_eq!(op.kind, DerivedIndeterminate);
    assert_eq!(
        op.name,
        "bindings in deduction of template <class> typename decltype(check(declval<T>()))::missing old_root::operator<<(Stream &, const type-parameter-0-0 &)<old_root::X>"
    );
    assert!(op.pre.is_some() && op.post.is_none());
    let holder = one_side(&v, OneSidedSide::Pre, "check<old_root::X>(const old_root::X &)");
    assert_eq!(
        v.blame.as_ref().unwrap().attempts,
        [AttemptBlame { finding: 0, holder: Some(holder), outer: None }]
    );
    assert!(v.verdict.as_ref().unwrap().findings.iter().all(|f| f.key != Some(holder)));
    // A valid return type selects the template pre and the member post.
    let w = migrate(
        "fw",
        &stays.replace("typename decltype", "decltype").replace("::missing", ""),
        source,
    );
    refused(&w, 2);
    row(&w, Changed, "use(Stream &, old_root::X)", "ImplicitCastExpr", None);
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
    refused(&w, 2);
    row(
        &w,
        DerivedChanged,
        "old_root::hasN<const int *, bool (*)(const int &)>(const int *, const int *, unsigned int, bool (*&&)(const int &))::<default_argument 3>",
        "ImplicitCastExpr",
        None,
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
    // The primary wins twice. The failed partial match changes only in
    // its evidence and Kiln marks its places incomplete.
    let v = migrate("h", &stays, source);
    refused(&v, 2);
    let name = "bindings in the match of Switch<type-parameter-0-0, decltype(declval<Stream &>() << declval<T>())> for <old_root::X, void>";
    let partial = row(&v, DerivedChanged, name, "edges", Some("place/incomplete"));
    let op = row(
        &v,
        DerivedChanged,
        "bindings in deduction of template <class> typename enable_if<sizeof(T) == 0, void>::type old_root::operator<<(Stream &, type-parameter-0-0)<old_root::X>",
        "no_pair",
        Some("outer/unproven"),
    );
    assert!(op.post.is_none());
    outer(&v, op, partial);
    // Enabling the pre-image operator makes the partial win there.
    let w = migrate("hw", &stays.replace("== 0", "!= 0"), source);
    refused(&w, 5);
    row(&w, DerivedChanged, name, "head", Some("attempt/not-attempt"));
    row(&w, DerivedChanged, "Switch<old_root::X, void>::<definition>", "resolved", None);
    row(&w, DerivedChanged, "Switch<old_root::X, void>::n::<definition>", "IntegerLiteral", None);
}
