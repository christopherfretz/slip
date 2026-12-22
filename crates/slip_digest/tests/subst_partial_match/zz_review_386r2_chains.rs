//! Review probe (WP-548 r2): do the other keys Kiln WP-5479 newly places
//! (`VarInit`, `ConstexprBody`) make a failed-attempt chain prove through a
//! failed deduction, as `BaseClause` did before the r2 rule?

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

pub(super) fn zz_dump(tag: &str, src: &str) -> Vec<(String, Result<usize, &'static str>, Vec<String>)> {
    let (o, _) = digest_cpp(src, &RuleTable::empty(), &["-fclang-compat=19"]);
    let named = |k: &Digest| {
        o.names.iter().find(|(x, _)| x == k).map(|(_, n)| n.clone()).unwrap_or_default()
    };
    let mut rows: Vec<_> = o
        .attempts
        .iter()
        .map(|f| (named(&f.key), f.holders.as_ref().map(Vec::len).map_err(|e| *e), f.outers.iter().map(named).collect::<Vec<_>>()))
        .collect();
    rows.sort();
    for r in &rows {
        eprintln!("ZZFEED {tag}: {r:?}");
    }
    rows
}

pub(super) const VARINIT: &str = "
template <class T> constexpr bool v = Det<T>::value;
template <class T> typename E<v<T>>::type g(T);
int use() { return g(1); }
";
pub(super) const CONSTEXPR_BODY: &str = "
template <class T> constexpr bool cf() { return Det<T>::value; }
template <class T> typename E<cf<T>()>::type g(T);
int use() { return g(1); }
";
pub(super) const BASE_CLAUSE: &str = "
template <class T> struct B : Det<T> {};
template <class T> typename E<B<T>::value>::type g(T);
int use() { return g(1); }
";
pub(super) const ALIAS: &str = "
template <class T> typename E<Det<T>::value>::type g(T);
int use() { return g(1); }
";

#[test]
fn zz_review_386r2_dump_chains() {
    for (tag, tail) in [("varinit", VARINIT), ("constexpr-body", CONSTEXPR_BODY), ("base-clause", BASE_CLAUSE), ("alias", ALIAS)] {
        zz_dump(tag, &format!("{PRELUDE}{tail}"));
    }
}

/// A `BaseClause` key completed only inside a generic lambda's deduction (a
/// local template: no unit, `substitution/local`).
#[test]
fn zz_review_386r2_base_clause_in_a_local_deduction() {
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
    let rows = zz_dump("local", &src);
    let clause = rows.iter().find(|r| r.0 == "bindings in the base-clause of B<int>").expect("a feed for the base clause");
    assert_eq!((clause.1, clause.2.clone()), (Err("place/incomplete"), vec![]), "{rows:?}");
}
