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
//! A KNOWN LOST MOVE (WP-609). The operand units of the alias templates
//! (`HasF::<operands>`, `is_detected::<operands>`) are written by an
//! instantiation that only the pre-image makes. No record says which
//! substitution asked for it, so they stay `derived_changed` and the file
//! keeps its text, although the image is right. WP-575 is to read that record;
//! then this test publishes again. The rows by name:
//! `tests/wrong-images/wp391/a1-nested-attempts-left`.
//!
//! The observer is compiled by the oracle `clang++-19`, from which Kiln
//! infers `-fclang-compat=19`. At 22, `h(int)` is a perfect match and `h`
//! is never deduced (`slip_digest`'s
//! `nested_attempts_are_linked_to_the_key_they_were_made_in`).
use super::wp463_ladders::rows;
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
    let root = test_root("wp391-nested-attempt");
    let summary = wp438_judge::run_with_options(&root, "6", pre, policy, &[], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{summary:?}");
    let [frozen] = rows(&summary, "frozen_observers") else { panic!("{summary:?}") };
    assert_eq!(get_str(frozen, "cause"), Some("verify_rejected"));
    let rejected: Vec<_> = rounds_of(&summary)
        .iter()
        .filter_map(|r| get_field(r, "publication"))
        .flat_map(|p| rows(p, "rejected"))
        .collect();
    let [reader] = rejected[..] else { panic!("{summary:?}") };
    // The attempts are proven (WP-391), and the two operand units are left.
    let findings = get_field(reader, "findings").unwrap();
    assert_eq!(get_u64(findings, "derived_changed"), Some(2), "{findings:?}");
    assert_eq!(get_field(findings, "changed"), None);
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    assert_eq!(clang_runs_fixture(&root.join("src/m.cpp"), &root.join("pre"), None), 0);
}
