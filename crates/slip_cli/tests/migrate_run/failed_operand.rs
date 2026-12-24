//! KNOWN WRONG, a stated limit (`spec/verify.md` §4): the compilers differ, and
//! no real code is known that has it. In all three modes `slip migrate`
//! publishes the images of the `known_wrong_*` tests, and `slip verify` calls
//! them verified. Clang's value stays, and GCC's changes.
//!
//! An operand fails for every `T`, so the other choice is taken, before and
//! after the move. Clang and the front end stop there, and `hit(t)` in the next
//! operand is not looked up. GCC goes on. A read-only `acme` has
//! `hit(const K<int> &)`, which the lookup finds after the move, so GCC
//! instantiates `K<int>` earlier. The failure is in an attempt of its own (an
//! alias, a default argument), or the attempt is a deduction: where one
//! attempt has both operands, the image is refused
//! (`verify::associated_namespace_view`).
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

/// KNOWN WRONG, a stated limit: GCC 13 and 14 give 50 for the published image instead of 7.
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

/// The declaration that the failure is in, and what `PARTIAL` then asks. The
/// deductions ask nothing more.
const FORMS: [(&str, &str, &str); 7] = [
    ("alias", "template <class U> using al = decltype(miss(U()));\n", "al<T>() + hit(T())"),
    (
        "alias-and-call",
        "template <class U> using al = decltype(miss(U()));
template <class U> auto wrap(U u) -> decltype(hit(u));\n",
        "al<T>() + wrap(T())",
    ),
    (
        "class-default",
        "template <class U, class Z = decltype(miss(U()))> struct D { using type = int; };\n",
        "(typename D<T>::type(), hit(T()))",
    ),
    (
        "return-type",
        "template <class T> auto g(T) -> decltype(miss(T()) + hit(T()));
template <class T> constexpr char (&h(int, decltype(g(T())) * = 0))[9];\n",
        "",
    ),
    (
        "array-bound",
        "template <class T> constexpr auto h(int) -> char (&)[sizeof(miss(T()) + hit(T())) + 9];\n",
        "",
    ),
    (
        "template-default",
        "template <class T, class U = decltype(miss(T()) + hit(T()))> \
constexpr char (&h(int))[9];\n",
        "",
    ),
    (
        "noexcept",
        "template <class T> \
constexpr char (&h(int, char (*)[noexcept(miss(T()) + hit(T())) + 1] = 0))[9];\n",
        "",
    ),
];
const PARTIAL: &str = "template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(OPERANDS)>::type> \
{ static constexpr int v = 9; };\n";
const OTHER: &str = "template <class T> constexpr char (&h(...))[7];
template <class T> struct X { static constexpr int v = sizeof(h<T>(0)); };\n";
/// 50 if something defined `flag`.
const VALUE: &str = "namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
";

/// KNOWN WRONG, a stated limit: GCC 13 and 14 give 50 for each published image
/// instead of 7.
#[test]
fn known_wrong_a_lookup_after_a_failed_attempt_is_published() {
    let programs = FORMS.map(|(name, form, operands)| {
        let check = if operands.is_empty() {
            format!("{form}{OTHER}")
        } else {
            format!("{form}{}", PARTIAL.replace("OPERANDS", operands))
        };
        let hit = "namespace acme { int hit(const K<int> &); }\n";
        let program = Program {
            name,
            dep: format!("#pragma once\n{FRIEND}{hit}{check}"),
            main: format!("#include \"dep/dep.h\"\n{VALUE}"),
            older: true,
        };
        (program, [7, 7], [7, 50])
    });
    published_values("failed-attempt", &programs);
}
