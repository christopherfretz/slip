//! Review probes for WP-494 (round 1). Each asserts what the brief asks.

use super::*;

fn dump(tag: &str, v: &Shard) {
    let verdict = v.verdict.as_ref().unwrap();
    eprintln!(
        "{tag}: kind {:?} total {} by_outcome {}",
        verdict.kind,
        verdict.total,
        v.by_outcome.is_some()
    );
    for f in &verdict.findings {
        eprintln!("{tag}:   finding {:?} {}", f.kind, f.name);
    }
    if let Some(b) = v.blame.as_ref() {
        for e in &b.fields {
            eprintln!("{tag}:   field of finding {}: {}", e.finding, b.names[usize::try_from(e.name).unwrap()]);
        }
        for a in &b.attempts {
            eprintln!(
                "{tag}:   record pre={} kind={} unplaced={:?} failure={:?} diag={:?} places={:?}",
                a.pre, a.kind, a.unplaced, a.failure, a.diagnostic, a.places
            );
        }
    }
}

// Brief rule 5: a record Kiln marks place-incomplete stays refused (cause H).
// Test (a): H stays refused.
#[test]
fn zz_review332_h_place_incomplete_stays_refused() {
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
    let v = migrate("zz_review332_h", &stays, source);
    dump("H", &v);
    let unplaced = v
        .blame
        .as_ref()
        .map_or(0, |b| b.attempts.iter().filter(|a| a.unplaced.is_some()).count());
    eprintln!("H: unplaced records {unplaced}");
    assert!(unplaced > 0, "the H control has no place-incomplete record");
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "H accepted with a place-incomplete key");
    assert!(v.by_outcome.is_none(), "H accepted by outcome with a place-incomplete key");
}

// Brief test (a): the D control becomes accepted BY OUTCOME with its attempts listed.
#[test]
fn zz_review332_d_control_is_by_outcome() {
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
    let v = migrate("zz_review332_d", &stays, source);
    dump("D", &v);
    assert!(v.by_outcome.is_some(), "D labelled {:?}", v.verdict.as_ref().unwrap().kind);
}

// Attack 4: a viable but losing ADL candidate (no failed key) changes only
// the lookup routes of the produced alias row. The selected callee and the
// type are equal, so the image may be accepted, but the differing evidence
// must be listed in the report (brief item 2).
#[test]
fn zz_review332_losing_candidate_route_is_listed() {
    let v = migrate(
        "zz_review332_losing_route",
        "struct Base {};
namespace old_root { long choose(...); }
int choose(const Base&);",
        "namespace @ { struct X : Base {}; }
template<class T> using Read = decltype(choose(T{}));
using R = Read<@::X>;
",
    );
    dump("LR", &v);
    let differing = counter(&v, "verify.groups.differing");
    eprintln!("LR: groups.differing {differing:?}");
    let verdict = v.verdict.as_ref().unwrap();
    if verdict.kind == VerdictKind::Verified && differing.unwrap_or(0) > 0 {
        let listed = v
            .blame
            .as_ref()
            .map_or(0, |b| b.attempts.iter().filter(|a| a.unplaced.is_none()).count());
        assert!(listed > 0, "accepted with differing groups and nothing listed");
    }
}

// Brief test (b): a fail reason class change on an OUTCOME key is refused.
// The satisfaction of C<X> is used (static_assert, constexpr bool) and is
// false in both images: pre fails on int::type (a diagnostic), post on an
// undeclared callee (NoViableCallee).
#[test]
fn zz_review332_outcome_fail_class_change_is_refused() {
    let v = migrate(
        "zz_review332_fail_class",
        "namespace old_root { int helper(...); }",
        "namespace @ { struct X {}; }
template<class T> concept C = requires(T t) { typename decltype(helper(t))::type; };
static_assert(!C<@::X>);
constexpr bool b = C<@::X>;
",
    );
    dump("FC", &v);
    eprintln!("FC: groups.differing {:?}", counter(&v, "verify.groups.differing"));
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "fail class change accepted");
    assert!(v.by_outcome.is_none(), "fail class change accepted by outcome");
}

// Round 2: the bare-variable control of the coordinator's F1 decision.
#[test]
fn zz_review332r2_bare_variable_dump() {
    let v = migrate(
        "zz_review332r2_bare",
        "",
        "namespace @ { struct B {}; }
struct A {};
template<class U, class V> struct is_base { static constexpr bool value = __is_base_of(U,V); };
static_assert(!is_base<A, @::B>::value);
",
    );
    dump("BARE", &v);
}
