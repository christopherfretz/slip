//! KNOWN WRONG, and WP-692 is to treat it: in all three modes `slip migrate`
//! publishes the images of the first test, and `slip verify` calls them
//! verified.
//!
//! `g` has the return type `decltype(T::nope + hit(t))`. The first operand
//! fails for every `T`, so the other `g` is taken, before and after the move.
//! Clang and the front end stop there, and no record says that `hit(t)` was not
//! looked up. GCC goes on. A read-only `acme` has `hit(const K<int> &)`, which
//! the lookup finds after the move, so GCC instantiates `K<int>` earlier.
//! Clang's value stays.
//!
//! It needs no constraint. Verify accepts the images as equal, with no cause
//! that it waives. So the rule has to speak about what the skipped operand
//! would have looked up in each image.
use super::lost_candidate::{Program, Values, published_values};

/// `K<int>` defines `flag`, which is declared before.
const FRIEND: &str = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
";
/// `K<int>` asks for the size of `F`, and `has` keeps the first answer.
const KEPT: &str = "struct F;
template <class U, int = sizeof(U)> constexpr bool has(int) { return true; }
template <class> constexpr bool has(...) { return false; }
template <class, class U> struct id { using t = U; };
template <class T> struct K { enum : bool { v = has<typename id<T, F>::t>(0) }; };
";
const FAILS: &str = "namespace acme { int NAME(const K<int> &); }
template <class T> auto g(T t, int) -> decltype(T::nope + hit(t));
template <class T> int g(T, long);
";
const MOVE: &str = "namespace legacy { struct E { int v; }; }
int x = sizeof(g(legacy::E{}, 0));
";
/// What a program returns, by whether `K<int>` came first.
const FRIEND_MAIN: &str = "int seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];
int main() { return sizeof(seen) / sizeof(int); }
";
const KEPT_MAIN: &str = "struct F { int a; };
int main() { return K<int>::v ? 7 : 50; }
";

/// Both programs, with `name` for the function of the dependency.
fn publish(set: &str, name: &str, gcc: Values) -> Vec<String> {
    let program = |kind, dep: &str, main: &str| Program {
        name: kind,
        dep: format!("#pragma once\n{dep}{}", FAILS.replace("NAME", name)),
        main: format!("#include \"dep/dep.h\"\n{MOVE}{main}"),
        older: true,
    };
    let programs = [
        (program("friend", FRIEND, FRIEND_MAIN), [7, 7], gcc),
        (program("kept", KEPT, KEPT_MAIN), [7, 7], gcc),
    ];
    published_values(set, &programs)
}

/// KNOWN WRONG, WP-692: GCC 13 and 14 give 50 for the published image instead of 7.
#[test]
fn known_wrong_a_lookup_after_a_failed_operand_is_published() {
    publish("failed-operand", "hit", [7, 50]);
}

/// The dependency's function has another name, so nothing finds it.
#[test]
fn a_lookup_after_a_failed_operand_that_finds_nothing_keeps_the_value() {
    for image in publish("failed-operand-twin", "miss", [7, 7]) {
        assert!(image.contains("namespace acme"), "{image}");
    }
}
