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
//! and is lost with it): each is proven with it, and none is a finding.
//!
//! The operand units of the alias templates (`HasF::<operands>`, `is_detected::<operands>`)
//! are written by an instantiation that only the pre-image makes. No record says which
//! substitution asked for it, so they stay `derived_changed`, with no known place. The
//! outcome digest is equal, so the one pass publishes and lists them
//! (`spec/landed/migrate/WP-1104.md`). The compiled comparison needs the place and refuses: a
//! known lost move there since WP-609. The rows by name:
//! `tests/wrong-images/wp391/a1-nested-attempts-left`.
//!
//! The observer is compiled by the oracle `clang++-19`, from which Kiln
//! infers `-fclang-compat=19`. At 22, `h(int)` is a perfect match and `h`
//! is never deduced (`slip_digest`'s
//! `nested_attempts_are_linked_to_the_key_they_were_made_in`).
use super::one_pass::by_compiler;
use super::unplaced_ends::published_right;
use super::*;

const PATCH: [&str; 12] = [
    "-namespace legacy {",
    "-template <class, template <class...> class Op, class... Args> struct detector { using value_t = std::false_type; };",
    "+namespace acme {",
    "+} namespace legacy { template <class, template <class...> class Op, class... Args> struct detector { using value_t = std::false_type; };",
    "-template <class T> using HasF = decltype(std::declval<T>().f());",
    "-template <class T> std::enable_if_t<is_detected<HasF, T>::value, int> h(const T &) { return 1; }",
    "-inline int h(int) { return 2; }",
    "-inline int use() { return h(3); }",
    "+template <class T> using HasF = decltype(std::declval<T>().f()); } namespace acme {",
    "+template <class T> std::enable_if_t<::legacy::is_detected<::legacy::HasF, T>::value, int> h(const T &) { return 1; }",
    "+} namespace legacy { inline int h(int) { return 2; }",
    "+inline int use() { return h(3); } } namespace acme {",
];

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
    let root = test_root("wp391-nested-attempt-published");
    wp438_judge::run_text(&root, "", pre, policy, &[], (&ONE_PASS, "c++20"), |_| {});
    published_right(("wp391", &root), "c++20", "m.cpp", &PATCH, 0);
    let _judge = by_compiler();
    let root = test_root("wp391-nested-attempt");
    assert_eq!(
        wp438_judge::refused_once(&root, pre, policy, &[]),
        ["DerivedChanged m.cpp:6", "DerivedChanged m.cpp:7"]
    );
    assert_eq!(clang_runs_fixture(&root.join("src/m.cpp"), &root.join("pre"), None), 0);
}
