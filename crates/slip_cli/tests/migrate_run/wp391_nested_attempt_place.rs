//! WP-391: an attempt made inside another substitution is placed through
//! Kiln's chain (`subst:<outer key>`, Kiln §18.14.12), end to end.
//!
//! The template `h` moves from `legacy` to `acme`; `use()` stays and no
//! longer finds it, so the failed deduction of `h<int>` is lost on one
//! side. Clang 19: both images exit 0 (the selection is `legacy::h(int)`
//! in both). WP-345 accepts the lost deduction of `h<int>`, whose place is
//! the call in `use()`, the same in both images. The attempts made in it
//! (the bindings of the aliases `HasF<int>` and `std::enable_if_t<false,
//! int>`, the match of the partial specialization of `detector`) are each
//! linked to the key of the substitution they were made in, up to that
//! deduction (through the alias `is_detected<HasF, int>`, which succeeded
//! and is lost with it). Each strict difference has equal mapped outcomes.
//!
//! The operand units of the alias templates (`HasF::<operands>`,
//! `is_detected::<operands>`) stay `derived_changed`: proving them needs
//! Kiln's record of which substitution made them (a later pin).
//!
//! The observer is compiled by the oracle `clang++-19`, from which Kiln
//! infers `-fclang-compat=19`. At 22, `h(int)` is a perfect match and `h`
//! is never deduced (`slip_digest`'s
//! `nested_attempts_are_linked_to_the_key_they_were_made_in`).
use super::*;

#[test]
fn wp391_nested_attempts_proven_through_their_outer() {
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
    let r = wp390_line_neutral::run("wp391-nested-attempt", pre, policy);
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
            "bindings in alias legacy::is_detected<legacy::HasF, int>",
            "bindings in alias std::enable_if_t<false, int>",
            "bindings in deduction of template <class> typename enable_if<is_detected<legacy::HasF, T>::value, int>::type legacy::h(const type-parameter-0-0 &)<int>",
            "bindings in the match of legacy::detector<void, template-parameter-0-0, type-parameter-0-1...> for <void, legacy::HasF, int>",
            "legacy::HasF::<operands>",
            "legacy::is_detected::<operands>",
        ],
        "{:?}",
        r.report
    );
}
