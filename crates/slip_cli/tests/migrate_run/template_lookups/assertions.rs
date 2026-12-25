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
/// after. The ordinary mode compares as in the open world and refuses them.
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
            refuses(&program, name, standard, &[], 7, &AS_BEFORE);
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
            for mode in MODES {
                let mode = [mode, &["--open-world"]].concat();
                refuses(&program, name, standard, &mode, 7, &AS_BEFORE);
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

/// Why an image is refused: the unit that the engine names for a finding, if it
/// can name one, and the findings of the reader in the judged modes.
struct Refusal(Option<&'static str>, &'static [&'static str]);

/// The class and its assertion are compared as if there were no WP-782.
const AS_BEFORE: Refusal = Refusal(None, &["added", "changed", "removed"]);

/// Every program returns `value`, no unit moves, and `why` is what the first
/// image was refused for. The ordinary mode accepts no pair, so the class and
/// its assertion keep their findings there beside those of `why`.
fn refuses(
    program: &Program,
    name: &str,
    standard: &str,
    options: &[&str],
    value: i32,
    why: &Refusal,
) {
    let ran = program.ran_in(name, standard, options);
    let at = format!("{name} {standard} {options:?}");
    ran.has_no_patch("base_verified");
    assert_eq!(ran.before, vec![value; ran.before.len()], "{at}");
    let census = ran.summary.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(0), "{at}");
    if options.starts_with(ENGINE) {
        let units = rows(ran.control(), "stays").iter().flat_map(|stay| rows(stay, "units"));
        let found = units.filter(|u| get_str(u, "reason") == Some("finding"));
        let found: Vec<_> = found.map(|u| get_str(u, "name").unwrap()).collect();
        assert_eq!(found, Vec::from_iter(why.0), "{at}");
    }
    let as_before = if options.is_empty() { AS_BEFORE.1 } else { &[] };
    let expected = why.1.iter().chain(as_before).copied().collect();
    assert_eq!(findings(&ran, options), expected, "{at}");
}

/// The findings of `m.cpp` in the first rejected image, by the names of the
/// ordinary mode's counts.
fn findings<'a>(ran: &'a Ran, options: &[&str]) -> BTreeSet<&'a str> {
    if !options.starts_with(ENGINE) && !options.starts_with(LADDERS) {
        let publication = rows(&ran.summary, "rounds")[0].get("publication").unwrap();
        let [reader] = rows(publication, "rejected") else { panic!("{publication:?}") };
        let Some(Value::Object(counts)) = reader.get("findings") else { panic!("{reader:?}") };
        return counts.iter().map(|(kind, _)| kind.as_str()).collect();
    }
    let refuted = &rows(report(&ran.summary), "blame")[0];
    let kinds =
        rows(refuted, "refutations").iter().filter_map(|r| get_str(r.get("evidence")?, "kind"));
    kinds
        .map(|kind| match kind {
            "Added" => "added",
            "Removed" => "removed",
            "Changed" => "changed",
            "DerivedChanged" => "derived_changed",
            "DerivedOnlyPost" => "derived_only_post",
            "SideEffectUnplaced" => "side_effect_unplaced",
            other => panic!("{other}"),
        })
        .collect()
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

/// The class and its assertion are not accepted, and the instantiation adds a
/// row of what it selects now.
const SELECTED: Refusal = Refusal(
    Some("legacy::Reg"),
    &["added", "changed", "derived_changed", "derived_only_post", "removed"],
);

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
                refuses(&program, name, standard, mode, 5, &SELECTED);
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
    let completes = last.replacen('\n', "\nnamespace $NS { struct Late {}; }\n", 1);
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
            // The judges accept the pair, and not what the call instantiates.
            let why = match name {
                "operand-too-early" => Refusal(Some("legacy::Done"), &["derived_changed"]),
                _ => Refusal(Some("legacy::Reg"), &["derived_only_post"]),
            };
            for mode in MODES {
                refuses(&program, name, standard, mode, 5, &why);
            }
        }
    }
}

/// The same templates that nothing instantiates are published in the judged
/// modes: the closed world says that no other unit does (`spec/verify.md`
/// §1.1). The ordinary mode does not rest on it.
#[test]
fn wp782_an_unused_assertion_changes_in_the_closed_world() {
    for (name, program) in wrong() {
        let program = program.with("m.cpp", main("return get();").1);
        for standard in ENDS {
            let name = format!("{name}-unused");
            for mode in [ENGINE, LADDERS] {
                program.ran_in(&name, standard, mode).publishes(5);
            }
            refuses(&program, &name, standard, &[], 5, &AS_BEFORE);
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
    let why = Refusal(
        Some("legacy::run()"),
        &["changed", "derived_changed", "derived_only_post", "side_effect_unplaced"],
    );
    for standard in ENDS {
        let moved = program.moved("defines-a-friend", standard);
        assert_eq!(moved, [11, 5][..moved.len()], "{standard}");
        for mode in MODES {
            refuses(&program, "defines-a-friend", standard, mode, 5, &why);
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
                refuses(&program, name, standard, mode, 7, &AS_BEFORE);
            }
        }
    }
}

/// An operator or a function that arrives names `&other::Reg<char>::r`, whose
/// initializer changes a counter. Both images instantiate that variable, with
/// equal units; the substitution or the call only does it earlier, so it is
/// initialized first. The order is unspecified ([basic.start.dynamic]/1) and
/// verify does not compare it (`spec/verify.md`, "The order of start-up"): a
/// function template (`function`), an assertion with such a candidate
/// (`assertion`) and one with such an operand (`operand`) are published in the
/// judged modes. The ordinary mode refuses all three for the lookup. clang++ 19
/// and g++ 13 give the same values, at C++17 and C++23.
#[test]
fn wp782_known_limit_an_operand_can_change_the_order_of_start_up() {
    let other = "namespace other {
inline int count = 0;
template <class T> struct Reg { static int r; };
template <class T> int Reg<T>::r = (count = count * 2 + (int)sizeof(T));
template <class T> struct Ch { using c = char; };
struct W {}; constexpr bool operator<(W, long) { return true; }
}\n";
    let own = "struct K { int k = 0; }; constexpr bool operator<(K a, K b) { return a.k < b.k; }\n";
    let candidate =
        "template <class T, bool = (&other::Reg<typename other::Ch<T>::c>::r != nullptr)>
constexpr bool operator<(T, long) { return true; }\n";
    let operand = "template <class T> constexpr auto make(int, T) { return (char)(&other::Reg<char>::r != nullptr); }\n";
    for (name, arriving, template, zero, why) in [
        (
            "function",
            candidate,
            "template <class T> constexpr int f() { return T{} < 1 ? 0 : 1; }\n",
            "acme::f<other::W>()",
            &["changed"][..],
        ),
        (
            "assertion",
            candidate,
            "template <class T> struct S { static_assert(T{} < 1); static constexpr int v = 0; };\n",
            "acme::S<other::W>::v",
            AS_BEFORE.1,
        ),
        (
            "operand",
            operand,
            "template <class A, unsigned long N> struct Arr { static constexpr bool ok = N == 1; };
template <class T> constexpr char make(T, long) { return 1; }
template <class T> struct S {
  static_assert(T{} < 1 && Arr<char, sizeof(make(1, 1))>::ok); static constexpr int v = 0;
};\n",
            "acme::S<int>::v",
            AS_BEFORE.1,
        ),
    ] {
        let body = format!(
            "int z = {zero}; int *a = &other::Reg<int>::r, *b = &other::Reg<char>::r;
return z + other::count + K().k + (a == b);"
        );
        let program = arrives(&format!("{own}{arriving}"), other, template, &body);
        for standard in ENDS {
            for mode in MODES {
                let ran = program.ran_in(&format!("start-{name}"), standard, mode);
                let values = (&ran.before[..], ran.after.as_deref());
                let after = (!mode.is_empty()).then_some(&[6, 6][..]);
                assert_eq!(values, (&[9, 9][..], after), "{name} {standard} {mode:?}");
                if mode.is_empty() {
                    ran.has_no_patch("base_verified");
                    let expected = why.iter().copied().collect();
                    assert_eq!(findings(&ran, mode), expected, "{name} {standard}");
                }
            }
        }
    }
}
