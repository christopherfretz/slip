//! zz probe (not for landing): the place of a nested substitution attempt.
//!
//! The template `h` moves from `legacy` to `acme`; `use()` stays and no
//! longer finds it, so the failed deduction of `h<int>` is lost on one
//! side. Clang 19: both images exit 0 (the selection is `legacy::h(int)`
//! in both), and WP-345 accepts the lost deduction of `h<int>` itself,
//! whose place is the call in `use()`, the same in both images. The
//! attempts nested in it (the bindings of the aliases `HasF<int>` and
//! `std::enable_if_t<false, int>`, the match of the partial
//! specialization of `detector`) and the operand units of the alias
//! templates they instantiate have a `Subst` place: Kiln records no
//! construct for them, only the outer substitution, so WP-345 cannot
//! prove they are the same attempt in both images (`place/no-construct`),
//! and each one-sided operand unit is `derived_changed`. Verify rejects
//! a correct migration.
//!
//! The record asked of Kiln: for an attempt made inside another
//! substitution, its place as the outer attempt (its key, or the row of
//! the construct that made the outer attempt), so the nested attempt is
//! placed where the attempt that linked it is placed.
use super::*;

#[test]
fn zz_kiln_nested_attempt_place() {
    let pre = "\
#include <type_traits>
#include <utility>
namespace legacy {
template <class, template <class...> class Op, class... Args> struct detector { using value_t = std::false_type; };
template <template <class...> class Op, class... Args> struct detector<std::void_t<Op<Args...>>, Op, Args...> { using value_t = std::true_type; };
template <template <class...> class Op, class... Args> using is_detected = typename detector<void, Op, Args...>::value_t;
template <class T> using HasF = decltype(std::declval<T>().f());
template <class T> std::enable_if_t<is_detected<HasF, T>::value, int> h(const T &) { return 1; }
inline int h(int) { return 2; }
inline int use() { return h(3); }
}
int main() { return legacy::use() == 2 ? 0 : 1; }
";
    let policy = "\
stay legacy::detector
stay legacy::is_detected
stay legacy::HasF
stay legacy::h(int)
stay legacy::use()
";
    let r = super::wp390_line_neutral::run("zz-nested-attempt", pre, policy);
    assert_eq!(r.codes, (0, 0), "{}", r.post);
    assert_eq!(get_str(&r.report, "verdict"), Some("not_verified"), "{:?}", r.report);
    let Some(Value::Array(groups)) =
        get_field(&r.report, "findings").and_then(|f| get_field(f, "groups"))
    else {
        panic!("no findings: {:?}", r.report)
    };
    let changed: Vec<&str> = groups
        .iter()
        .filter(|g| get_str(g, "kind") == Some("derived_changed"))
        .map(|g| get_str(g, "name").unwrap())
        .collect();
    assert_eq!(
        changed,
        [
            "bindings in alias legacy::HasF<int>",
            "bindings in alias std::enable_if_t<false, int>",
            "bindings in the match of legacy::detector<void, template-parameter-0-0, \
             type-parameter-0-1...> for <void, legacy::HasF, int>",
            "legacy::HasF::<operands>",
            "legacy::is_detected::<operands>",
        ],
        "{:?}",
        r.report
    );
}
