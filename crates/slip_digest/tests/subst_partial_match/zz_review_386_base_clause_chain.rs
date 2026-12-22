//! Review probe (WP-548 pin move). Since Kiln places a class template
//! specialization's `BaseClause` key at every class completion request,
//! a chain of failed attempts whose top is such a key, completed only
//! inside a failed function template deduction, now proves through that
//! deduction (`SelectionPlace::Subst(<deduction key>)`) up to the call in
//! `use()`. On the previous pin the same key was `place/incomplete` and
//! nothing below it proved. Any other reader of the class adds a place
//! that is not a substitution, so the chain refuses again.

use super::*;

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

#[test]
fn zz_review_386_base_clause_completed_in_a_failed_deduction_now_proves() {
    let (o, _) = digest_cpp(PRE, &RuleTable::empty(), &["-fclang-compat=19"]);
    // Previous pin: (Err("place/incomplete"), []).
    assert_eq!(feed_of(&o, CLAUSE), (Ok(0), vec![DEDUCTION.to_owned()]));
    assert_eq!(feed_of(&o, DEDUCTION).0, Ok(1), "proved at the call in use()");
}

#[test]
fn zz_review_386_any_other_reader_of_the_class_refuses_again() {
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
