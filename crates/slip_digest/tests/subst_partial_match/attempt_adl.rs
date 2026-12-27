//! A failed match's ADL set across a namespace the edit splits.
//!
//! `n::Opt<int>` derives from `Store<int>`, so `n` is associated through
//! `Out`, `Opt<int>` and `Store<int>`. The post moves `Store` into `m`
//! (rule `m -> n`): Kiln's ADL set now has `n` and `m`, and the rule maps
//! both to `n`. The attempt writes one entry per mapped scope, the bringers
//! united, so the split alone verifies. A candidate the moved half adds is
//! a route of its own and still rejects the attempt.

use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::whole_sets::WholeSets as _;

use super::attempts::failed_match;
use super::*;

const SPLIT: &str = "
template <class T> T &&declval();
MOVED
namespace n {
struct Out {};
KEPT
template <class T> struct Opt : BASE<T> {};
Out &operator<<(Out &, int);
}
template <class T, class = void> struct Streams { static constexpr bool value = false; };
template <class T>
struct Streams<T, decltype((void)(declval<n::Out &>() << declval<const T &>()))> {
  static constexpr bool value = true;
};
bool use() { return Streams<n::Opt<int>>::value; }
";

const STORE: &str = "template <class T> struct Store {};";

/// The pre: `Store` in `n`.
fn whole() -> String {
    SPLIT.replace("MOVED", "").replace("KEPT", STORE).replace("BASE", "Store")
}

/// The post: `Store` (and `extra`) in `m`.
fn split(extra: &str) -> String {
    SPLIT
        .replace("MOVED", &format!("namespace m {{ {STORE} {extra} }}"))
        .replace("KEPT", "")
        .replace("BASE", "m::Store")
}

/// The failed match's operator row: its ADL namespaces, by name.
fn adl_namespaces(ast: &Ast) -> Vec<String> {
    let refs = &ast.written_refs;
    let id = failed_match(ast);
    // `declval`'s rows have an ADL set with no namespace; the operator's has one.
    let rows: Vec<_> = refs
        .subst_rows(id)
        .iter()
        .filter_map(|row| row.adl)
        .filter(|&adl| !refs.whole_adl(adl).unwrap().namespaces().is_empty())
        .collect();
    let [adl] = rows.as_slice() else { panic!("one row with associated namespaces, got {rows:?}") };
    let mut names: Vec<String> = refs
        .whole_adl(*adl)
        .unwrap()
        .namespaces()
        .iter()
        .map(|&ns| match ast.names.view(ast.decls.get(ns).name()) {
            DeclNameView::Identifier(sym) => ast.symbols().as_str(sym).to_owned(),
            other => panic!("a named namespace, got {other:?}"),
        })
        .collect();
    names.sort();
    names
}

/// One failed match on each side, the same one, which counts one lookup.
fn assert_undecided_attempt(pre: &Output, post: &Output) -> String {
    let [(attempt, cause)] = substitution_causes(pre).try_into().expect("one undecided match");
    assert_eq!(cause, Cause::Unaccounted("substitution/unaccounted"));
    assert_eq!(substitution_causes(post), [(attempt.clone(), cause)]);
    assert_eq!(unit_names(pre), [attempt.as_str()]);
    assert_eq!(unit_names(post), [attempt.as_str()]);
    attempt
}

/// The split alone changes no section, so nothing is seen to differ. It was
/// verified until Kiln WP-6366: `declval<const T &>()` as an operand completes
/// `Opt<int>`, no row of the match names that class, and the key counts one. So
/// the match is undecided on both sides. It verifies again when the front end
/// records the completed class.
#[test]
fn split_associated_namespace_with_equal_routes_verifies() {
    let (pre, a) = inspect_cpp(&whole(), &RuleTable::empty(), &[], |ast| {
        assert_eq!(adl_namespaces(ast), ["n"]);
    });
    let (post, b) = inspect_cpp(&split(""), &relocate_rule(), &[], |ast| {
        assert_eq!(adl_namespaces(ast), ["m", "n"]);
    });
    let attempt = assert_undecided_attempt(&pre, &post);
    assert_eq!(a.streams.0.keys().collect::<Vec<_>>(), b.streams.0.keys().collect::<Vec<_>>());
    assert!(differing(&a, &b).is_empty(), "{:?}", differing(&a, &b));
    let pair = compare(&pre, &post);
    assert_eq!(pair.kind, VerdictKind::Mismatch, "{pair:?}");
    assert_eq!(pair.findings, [(FindingKind::DerivedIndeterminate, attempt)], "{pair:?}");
}

/// The wrong image is rejected by the two declarations that it adds. The match
/// rejected it too, as `DerivedChanged`, until Kiln WP-6366 charged the class
/// that it completes: its section still differs, but the row is undecided. It
/// comes back when the front end records the completed class (Kiln WP-6780).
#[test]
fn split_associated_namespace_with_a_new_candidate_rejects() {
    let (pre, a) = digest_cpp(&whole(), &RuleTable::empty(), &[]);
    // A candidate the moved half brings: found by ADL in `m`, not viable,
    // so the match still fails and only its routes differ.
    let (post, b) = inspect_cpp(
        &split("struct Tag {}; void operator<<(Tag, Tag);"),
        &relocate_rule(),
        &[],
        |ast| {
            assert_eq!(adl_namespaces(ast), ["m", "n"]);
        },
    );
    let attempt = assert_undecided_attempt(&pre, &post);
    assert_eq!(a.streams.0.keys().collect::<Vec<_>>(), b.streams.0.keys().collect::<Vec<_>>());
    assert_eq!(differing(&a, &b), BTreeSet::from([Section::Attempt]));
    let pair = compare(&pre, &post);
    assert_eq!(pair.kind, VerdictKind::Mismatch, "{pair:?}");
    let tag = |name: &str| (FindingKind::Added, name.to_owned());
    let expected = BTreeSet::from([
        tag("m::Tag"),
        tag("m::operator<<(m::Tag, m::Tag)"),
        (FindingKind::DerivedIndeterminate, attempt),
    ]);
    assert_eq!(pair.findings.iter().cloned().collect::<BTreeSet<_>>(), expected, "{pair:?}");
}
