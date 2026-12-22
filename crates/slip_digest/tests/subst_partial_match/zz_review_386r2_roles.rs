//! Review probe (WP-548 r2, head pin only): the roles and membership Kiln
//! records on each key's places in the chain shapes.

use super::*;
use super::zz_review_386r2_chains::*;

const PRE2: &str = "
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

#[test]
fn zz_review_386r2_dump_roles() {
    for (tag, tail) in [("varinit", VARINIT), ("constexpr-body", CONSTEXPR_BODY), ("base-clause", BASE_CLAUSE), ("alias", ALIAS),
        ("base-clause+sizeof", "template <class T> struct B : Det<T> {};\ntemplate <class T> typename E<B<T>::value>::type g(T);\nint use() { return g(1); }\nint other() { return sizeof(B<int>); }\n")] {
        let src = format!("{PRE2}{tail}");
        inspect_cpp(&src, &RuleTable::empty(), &["-fclang-compat=19"], |ast: &Ast| {
            let refs = &ast.written_refs;
            let idx = refs.subst_outcome_index();
            for (id, k) in refs.subst_keys() {
                let places: Vec<_> = refs.subst_attempt_places_with_roles(id).collect();
                eprintln!(
                    "ZZROLE {tag}: key#{} kind={:?} outcome={:?} places={:?} membership={:?} owners={:?} incomplete={:?} delegations={:?}",
                    id.index(), k.kind, k.outcome, places, idx.key_membership(id), idx.key_owners(id),
                    refs.subst_place_incomplete(id), refs.subst_delegations_with_roles(id).collect::<Vec<_>>()
                );
            }
        });
    }
}
