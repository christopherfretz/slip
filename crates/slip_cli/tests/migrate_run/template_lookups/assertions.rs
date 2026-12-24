//! WP-782. A read-only class template has a dependent `static_assert`, and the
//! lookup of an operator in it gains the owned ones that arrive. The key of an
//! assertion has its content, so the class and the assertion are compared
//! together (`spec/verify.md` §4 step 2r). Every matrix runs in the three modes
//! at C++17, the oldest standard, and C++23.
use super::programs::{HEAD, Program, main, program};
use super::*;

const ENDS: [&str; 2] = ["c++17", "c++23"];

/// `K` has every comparison, and so has the wrapper `V`, by templates.
fn compares() -> String {
    let both = |op| {
        format!(
            "constexpr bool operator{op}(K a, K b) {{ return a.k {op} b.k; }}
template <class T> constexpr bool operator{op}(const V<T> &a, const V<T> &b) {{ return a.t {op} b.t; }}\n"
        )
    };
    let all = ["<", "<=", ">", ">=", "==", "!="].map(both).concat();
    format!("struct K {{ int k = 0; }}; template <class T> struct V {{ T t; }};\n{all}")
}

/// `own` is owned and arrives in `acme`, where the read-only `template` is.
fn arrives(own: &str, other: &str, template: &str, body: &str) -> Program {
    let own = format!(
        "{HEAD}#include \"dep/other.h\"\nnamespace $NS {{\n{own}}}\n#include \"dep/t.h\"\n"
    );
    program([
        main(body),
        ("own.h", own),
        ("dep/other.h", format!("{HEAD}{other}")),
        ("dep/t.h", format!("{HEAD}namespace acme {{\n{template}}}\n")),
    ])
}

/// A pointer with spare bits, whose traits have two assertions.
const SPARE_BITS: &str =
    "template <class T> struct Limits { static constexpr int digits = 8 * sizeof(T); };
template <class T> struct Traits { static constexpr int Free = 3; };
template <class P, unsigned Bits, class Tr> struct Info {
  static_assert(Tr::Free < Limits<unsigned long>::digits, \"too many bits are free\");
  static_assert(Bits <= Tr::Free, \"too few bits are free\");
  static long get(long v) { return v & ((1L << Tr::Free) - 1); }
};
template <class P, unsigned Bits, class I = unsigned, class Tr = Traits<P>> struct Pair {
  long v; int bits() const { return (int)Info<P, Bits, Tr>::get(v); }
};
";
/// A size that has to be small enough for a member of type `F`.
const SMALL_SIZE: &str = "template <unsigned Size_, class F> class Sizer {
  static_assert(Size_ <= F(~0U), \"the size is too large\");
public:
  enum { Size = Size_ };
};
template <unsigned N> constexpr int len(const char (&)[N]) { return Sizer<N, unsigned short>::Size; }
";
/// Used by nothing that is compared.
const UNUSED: &str = "return 7 + K().k;";

/// A call that is written only as a value inside the condition.
const ARRAY: &str =
    "template <class A, unsigned long N> struct Arr { static constexpr bool ok = N == 1; };\n";
const IN_OPERAND: &str = "static_assert(T{} < 1 && Arr<char, sizeof(make(1, 1))>::ok);";

fn class(members: &str) -> String {
    format!("template <class T> struct S {{ {members} static constexpr int v = 0; }};\n")
}

/// The two forms of a large code base, with one instantiation, with two and
/// with none, and an operand that takes another plain function. 7 before and
/// after. The ordinary mode has no closed world to rest a definition on: its
/// end is pinned here, an empty patch at `base_verified`.
#[test]
fn wp782_an_assertion_that_gains_operators_stays_right_when_its_instantiations_keep_theirs() {
    let plain = "constexpr char make(int, int) { return 1; }\n";
    let own = format!("{}{plain}", compares());
    let operand = format!("{ARRAY}{}{}", plain.replace("int)", "long)"), class(IN_OPERAND));
    for (name, template, body) in [
        ("bits-once", SPARE_BITS, "return acme::Pair<int *, 2>{23}.bits() + K().k;"),
        (
            "bits-twice",
            SPARE_BITS,
            "return acme::Pair<int *, 2>{4}.bits() + acme::Pair<char *, 1, int>{3}.bits() + K().k;",
        ),
        ("bits-unused", SPARE_BITS, UNUSED),
        ("size-once", SMALL_SIZE, "return acme::len(\"abcdef\") + K().k;"),
        ("size-twice", SMALL_SIZE, "return acme::len(\"abc\") + acme::len(\"ab\") + K().k;"),
        ("size-unused", SMALL_SIZE, UNUSED),
        ("operand", &operand, "return acme::S<int>::v + 7 + K().k;"),
        ("operand-unused", &operand, UNUSED),
    ] {
        let program = arrives(&own, "", template, body);
        for standard in ENDS {
            for mode in [ENGINE, LADDERS] {
                program.ran_in(name, standard, mode).publishes(7);
            }
            refuses(&program, name, standard, &[], 7);
        }
    }
}

/// Without the closed world nothing is published, used or not.
#[test]
fn wp782_an_assertion_that_gains_operators_changes_nothing_in_the_open_world() {
    let own = compares();
    for (name, body) in [("open-used", "return acme::len(\"abcdef\") + K().k;"), ("open", UNUSED)] {
        let program = arrives(&own, "", SMALL_SIZE, body);
        for standard in ENDS {
            for mode in [ENGINE, LADDERS] {
                refuses(&program, name, standard, &[mode, &["--open-world"]].concat(), 7);
            }
        }
    }
}

/// An assertion may name what moves: it is compared as before.
#[test]
fn wp782_an_owned_assertion_that_names_what_moves_moves_with_it() {
    let own = compares()
        + "template <class T> constexpr bool fits(T a) { return a < 1; }
template <class T> struct S {
  static_assert(fits(T{})); static_assert(K{} == K{}); static constexpr int v = 7;
};
";
    let program = arrives(&own, "", "", "return S<int>::v + K().k;");
    for standard in ENDS {
        for mode in MODES {
            program.ran_in("names-mover", standard, mode).publishes(7);
        }
    }
}

fn refuses(program: &Program, name: &str, standard: &str, options: &[&str], value: i32) {
    let stop = if options.starts_with(ENGINE) { "rejected" } else { "base_verified" };
    refuses_at(program, name, standard, options, value, stop);
}

fn refuses_at(
    program: &Program,
    name: &str,
    standard: &str,
    options: &[&str],
    value: i32,
    stop: &str,
) {
    let ran = program.ran_in(name, standard, options);
    let at = format!("{name} {standard} {options:?}");
    assert!(ran.patch.is_empty(), "{at}: {}", ran.patch);
    assert_eq!(ran.stop(), stop, "{at}");
    assert_eq!(ran.before, vec![value; ran.before.len()], "{at}");
}

/// The operator of `acme` for a `W`. The one that arrives is better.
const OTHER: &str = "namespace other {
struct W { int w = 1; };
constexpr bool operator<(W, long) { return true; }
}
";
/// Whoever instantiates `Reg<T>::r` changes the result from 5 to 11.
const REGISTERS: &str = "inline int count = 5;
template <class T> struct Reg { static int r; };
template <class T> int Reg<T>::r = (count = 11);
inline int get() { return count; }
";

/// Programs whose assertion holds before and after, and selects something else
/// that has an effect.
fn wrong() -> Vec<(&'static str, Program)> {
    let less = |result: &str| {
        format!(
            "{REGISTERS}template <class T> constexpr {result} operator<(other::W, T) {{ return &Reg<T>::r != nullptr; }}\n"
        )
    };
    let used = "return acme::S<other::W>::v + get();";
    let selects = |result, before: &str, members| {
        arrives(&less(result), OTHER, &format!("{before}{}", class(members)), used)
    };
    vec![
        ("effect", selects("bool", "", "static_assert(T{} < 1);")),
        (
            "effect-of-an-argument",
            selects(
                "bool",
                "constexpr bool one(bool) { return true; }\n",
                "static_assert(one(T{} < 1));",
            ),
        ),
        ("effect-of-sizeof", selects("auto", "", "static_assert(sizeof(T{} < 1) == 1);")),
        // The first assertion is right, and the class stays with the second.
        (
            "one-of-two",
            selects("bool", "", "static_assert(decltype(T::w){} < 1); static_assert(T{} < 1);"),
        ),
    ]
}

#[test]
fn wp782_an_assertion_that_selects_a_gained_function_is_refused() {
    for (name, program) in wrong() {
        for standard in ENDS {
            let moved = program.moved(name, standard);
            assert_eq!(moved, vec![11; moved.len()], "{name} {standard}");
            for mode in MODES {
                refuses(&program, name, standard, mode, 5);
            }
        }
    }
}

/// Programs whose assertion keeps what it selects, while a call in an operand
/// takes another function. The type of the call has no owned name, and the
/// condition holds only its value.
fn wrong_operands() -> Vec<(&'static str, Program)> {
    let wrong = |before: &str, make: &str, assertion: &str, body: &str| {
        let own = format!("{}{REGISTERS}{before}{make}\n", compares());
        let fits = "template <class T> constexpr char make(T, long) { return 1; }\n";
        arrives(&own, "", &format!("{ARRAY}{fits}{}", class(assertion)), body)
    };
    let used = "return acme::S<int>::v + get() + K().k;";
    let deduced =
        "template <class T> constexpr auto make(int, T) { return (char)(&Reg<T>::r != nullptr); }";
    let (_, last) = main("return acme::S<int>::v + Done<Late>::v + K().k;");
    let completes = last.replacen("\n", "\nnamespace $NS { struct Late {}; }\n", 1);
    vec![
        ("operand-value", wrong("", deduced, IN_OPERAND, used)),
        // The call is not dependent: no instantiation is needed for its effect.
        ("operand-value-unused", wrong("", deduced, IN_OPERAND, "return get() + K().k;")),
        (
            "operand-type",
            wrong("", deduced, "static_assert(T{} < 1 && sizeof(decltype(make(1, 1))) == 1);", used),
        ),
        // Both images name the signature. Its body is new.
        (
            "operand-body",
            wrong(
                "",
                "template <class T> constexpr char make(int, T) { return &Reg<T>::r != nullptr; }
using Signature = decltype(make(1, 1)); static_assert(sizeof(Signature) == 1);",
                "static_assert(T{} < 1 && Arr<char, make(1, 1)>::ok);",
                used,
            ),
        ),
        // It asks for a class before that is complete, and the answer stays.
        (
            "operand-too-early",
            wrong(
                "struct Late; template <class T> struct Id { using type = Late; };
template <class T, class = void> struct Done { static constexpr int v = 11; };
template <class T> struct Done<T, decltype(void(sizeof(T)))> { static constexpr int v = 5; };
",
                "template <class T> constexpr auto make(int, T) { return (char)(Done<typename Id<T>::type>::v != 0); }",
                IN_OPERAND,
                "",
            )
            .with("m.cpp", completes),
        ),
    ]
}

#[test]
fn wp782_an_operand_that_selects_a_gained_function_with_an_effect_is_refused() {
    for (name, program) in wrong_operands() {
        for standard in ENDS {
            let moved = program.moved(name, standard);
            assert_eq!(moved, vec![11; moved.len()], "{name} {standard}");
            for mode in MODES {
                // The pair is accepted. What the call instantiates is not.
                if mode == LADDERS {
                    refuses_at(&program, name, standard, mode, 5, "reader_not_accepted");
                } else {
                    refuses(&program, name, standard, mode, 5);
                }
            }
        }
    }
}

/// The same templates that nothing instantiates are published: the closed world
/// says that no other unit does (`spec/verify.md` §1.1).
#[test]
fn wp782_an_unused_assertion_changes_in_the_closed_world() {
    for (name, program) in wrong() {
        let program = program.with("m.cpp", main("return get();").1);
        for standard in ENDS {
            let name = format!("{name}-unused");
            for mode in [ENGINE, LADDERS] {
                program.ran_in(&name, standard, mode).publishes(5);
            }
        }
    }
}

/// The operator that arrives is not selected, but trying it defines a friend
/// that a later lookup finds. clang gives 11 after the change, g++ keeps 5.
#[test]
fn wp782_a_gained_operator_that_defines_a_friend_without_being_selected_is_refused() {
    let own = "template <class T> constexpr typename other::Inject<T>::type operator<(T, long) { return 1; }
inline int none() { return 0; }
";
    let other = "namespace other {
struct W {}; struct Tag {};
constexpr auto flag(Tag);
template <class T> struct Inject { friend constexpr auto flag(Tag) { return 11; } using type = int; };
constexpr bool operator<(W, int) { return true; }
template <class T> constexpr int seen(int, char (*)[sizeof(flag(T()))] = nullptr) { return 11; }
template <class T> constexpr int seen(...) { return 5; }
}
";
    let template =
        "template <class T> struct S { static_assert(T{} < 1); static constexpr int v = 0; };\n";
    let body = "constexpr int zero = acme::S<other::W>::v;
return zero + other::seen<other::Tag>(0) + none();";
    let program = arrives(own, other, template, body);
    for standard in ENDS {
        let moved = program.moved("defines-a-friend", standard);
        assert_eq!(moved, [11, 5][..moved.len()], "{standard}");
        for mode in MODES {
            refuses(&program, "defines-a-friend", standard, mode, 5);
        }
    }
}

/// A friend has its content in its key too, but it grants access: it is not
/// paired. Two assertions with the same text have one key and are not either.
#[test]
fn wp782_friend_types_and_assertions_with_the_same_text_stay_strict_known_limit() {
    let own = compares();
    for (name, template) in [
        (
            "friend-type",
            "template <bool> struct Flag {};
template <class T> struct S { friend struct Flag<(sizeof(T{} < 1) > 0)>; static constexpr int v = 7; };\n",
        ),
        (
            "same-text",
            "template <class T> struct S {
  static_assert(T{} < 1); static_assert(T{} < 1); static constexpr int v = 7;
};\n",
        ),
    ] {
        let program = arrives(&own, "", template, "return acme::S<int>::v + K().k;");
        for standard in ENDS {
            for mode in MODES {
                refuses(&program, name, standard, mode, 7);
            }
        }
    }
}
