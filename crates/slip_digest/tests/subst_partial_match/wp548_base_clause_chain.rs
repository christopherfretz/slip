//! Permanent tests for WP-548 (Kiln §18.14.11 Rule B): a class template
//! specialization's `BaseClause` key is placed at every class completion
//! request (Kiln WP-5479), and those place links are placement-only (no
//! accounting reliance). Accordingly, `proof()` never treats a
//! `SelectionPlace::Subst(..)` place on a `BaseClause` key as a proving
//! place: when a `BaseClause` key has only `Subst(..)` places it answers
//! `place/incomplete` (keeping the previous pin's refusal so nothing in a
//! failed-attempt chain below it proves), and when it also has any
//! non-`Subst` place it refuses as `place/not-selection`. A non-`BaseClause`
//! key placed at `SelectionPlace::Subst(deduction)` still proves through the
//! deduction.

use std::collections::{BTreeMap, BTreeSet};

use super::*;

const PRELUDE: &str = "
template <class T> T &&declval();
template <class...> using void_t = void;
struct false_type { static constexpr bool value = false; };
struct true_type { static constexpr bool value = true; };
template <class, template <class...> class Op, class... Args> struct detector { using value_t = false_type; };
template <template <class...> class Op, class... Args>
struct detector<void_t<Op<Args...>>, Op, Args...> { using value_t = true_type; };
template <class T> using HasF = decltype(declval<T>().f());
template <class T> using Det = typename detector<void, HasF, T>::value_t;
template <bool B, class T = int> struct E {};
template <class T> struct E<true, T> { using type = T; };
int g(...);
";

const PRE: &str = "
template <class T> T &&declval();
template <class...> using void_t = void;
struct false_type { static constexpr bool value = false; };
struct true_type { static constexpr bool value = true; };
template <class, template <class...> class Op, class... Args> struct detector { using value_t = false_type; };
template <template <class...> class Op, class... Args>
struct detector<void_t<Op<Args...>>, Op, Args...> { using value_t = true_type; };
template <class T> using HasF = decltype(declval<T>().f());
template <class T> using Det = typename detector<void, HasF, T>::value_t;
template <bool B, class T = int> struct E {};
template <class T> struct E<true, T> { using type = T; };
int g(...);
template <class T> struct B : Det<T> {};
template <class T> typename E<B<T>::value>::type g(T);
int use() { return g(1); }
";

const CLAUSE: &str = "bindings in the base-clause of B<int>";
const DEDUCTION: &str = "bindings in deduction of template <class> typename E<B<T>::value, int>::type g(type-parameter-0-0)<int>";

/// `(holders or why, outers)` of the feed of the unit named `name`.
fn feed_of(o: &Output, name: &str) -> (Result<usize, &'static str>, Vec<String>) {
    let named = |k: &Digest| {
        o.names.iter().find(|(x, _)| x == k).map(|(_, n)| n.clone()).unwrap_or_default()
    };
    let feeds: Vec<_> = o.attempts.iter().filter(|f| named(&f.key) == name).collect();
    let [f] = feeds.as_slice() else { panic!("no one feed for {name}: {:?}", o.attempts) };
    (f.holders.as_ref().map(Vec::len).map_err(|e| *e), f.outers.iter().map(named).collect())
}

/// Whether key `start`'s outer chain resolves solely to proving holder feeds
/// (no unproven feed along the chain).
fn chain_proves(o: &Output, start: Digest) -> bool {
    let by_key: BTreeMap<Digest, _> = o.attempts.iter().map(|f| (f.key, f)).collect();
    let mut stack = vec![start];
    let mut seen = BTreeSet::new();
    while let Some(k) = stack.pop() {
        if !seen.insert(k) {
            continue;
        }
        let Some(f) = by_key.get(&k) else {
            return false;
        };
        let Ok(holders) = &f.holders else {
            return false;
        };
        if holders.is_empty() && f.outers.is_empty() {
            return false;
        }
        stack.extend(f.outers.iter().copied());
    }
    true
}

#[test]
fn wp548_base_clause_completed_in_a_failed_deduction_stays_unproven() {
    let (o, _) = digest_cpp(PRE, &RuleTable::empty(), &["-fclang-compat=19"]);
    assert_eq!(feed_of(&o, CLAUSE), (Err("place/incomplete"), vec![]));
    assert_eq!(feed_of(&o, DEDUCTION).0, Ok(1), "deduction itself still proves at use()");
    let named = |k: &Digest| {
        o.names.iter().find(|(x, _)| x == k).map(|(_, n)| n.clone()).unwrap_or_default()
    };
    let non_deduction: Vec<_> = o.attempts.iter().filter(|f| named(&f.key) != DEDUCTION).collect();
    assert!(
        non_deduction.len() >= 4,
        "expected BaseClause plus Det/detector/HasF below it, got: {:?}",
        non_deduction.iter().map(|f| named(&f.key)).collect::<Vec<_>>()
    );
    for f in non_deduction {
        assert!(
            !chain_proves(&o, f.key),
            "nothing in the chain below BaseClause may prove: {} -> {:?}",
            named(&f.key),
            f
        );
    }
}

#[test]
fn wp548_any_other_reader_of_the_class_refuses_not_selection() {
    for reader in [
        "int other() { return B<int>::value; }",
        "int other() { return sizeof(B<int>); }",
        "static_assert(!B<int>::value);",
        "int take(const false_type &);\nint other() { return take(B<int>{}); }",
        "constexpr bool b = __is_base_of(false_type, B<int>);",
    ] {
        let (o, _) =
            digest_cpp(&format!("{PRE}{reader}"), &RuleTable::empty(), &["-fclang-compat=19"]);
        assert_eq!(feed_of(&o, CLAUSE), (Err("place/not-selection"), vec![]), "{reader}");
    }
}

/// Control: a non-`BaseClause` key (the `Det<int>` alias template) placed at
/// `SelectionPlace::Subst(deduction)` still proves through the deduction,
/// confirming the `BaseClause` placement-only rule is not wider than
/// `SubstKind::BaseClause`.
#[test]
fn wp548_non_base_clause_key_in_failed_deduction_still_proves() {
    let src = format!(
        "{PRELUDE}\
         template <class T> typename E<Det<T>::value>::type g(T);\n\
         int use() {{ return g(1); }}\n"
    );
    let (o, _) = digest_cpp(&src, &RuleTable::empty(), &["-fclang-compat=19"]);
    let deduction = "bindings in deduction of template <class> typename E<Det<T>::value, int>::type g(type-parameter-0-0)<int>";
    let det = "bindings in alias Det<int>";
    assert_eq!(feed_of(&o, det), (Ok(0), vec![deduction.to_owned()]));
    assert_eq!(feed_of(&o, deduction).0, Ok(1), "deduction proves at the call in use()");
    let named = |k: &Digest| {
        o.names.iter().find(|(x, _)| x == k).map(|(_, n)| n.clone()).unwrap_or_default()
    };
    assert!(
        o.attempts.len() >= 4,
        "expected deduction + Det + detector + HasF, got: {:?}",
        o.attempts.iter().map(|f| named(&f.key)).collect::<Vec<_>>()
    );
    for f in &o.attempts {
        assert!(
            chain_proves(&o, f.key),
            "non-BaseClause chain under failed deduction must still prove: {} -> {:?}",
            named(&f.key),
            f
        );
    }
}

/// A generic lambda's local deduction has no outer unit. Its placement
/// link must leave the base clause incomplete before outer-unit lookup.
#[test]
fn wp548_base_clause_in_a_local_deduction_stays_incomplete() {
    let src = format!(
        "{PRELUDE}
template <class T> struct B : Det<T> {{}};
template <class F> auto pick(F f) -> decltype(f(0), 1) {{ return 1; }}
inline int pick(...) {{ return 2; }}
inline int use() {{
  auto l = [](auto x) -> typename E<B<decltype(x)>::value>::type {{ return 0; }};
  return pick(l);
}}
"
    );
    let (o, _) = digest_cpp(&src, &RuleTable::empty(), &["-fclang-compat=19"]);
    assert_eq!(feed_of(&o, CLAUSE), (Err("place/incomplete"), vec![]));
}
