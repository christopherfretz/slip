//! Probes on WP-782: right pairs that a failed candidate feeds, and the order
//! of start-up (`spec/verify.md`, "The order of start-up").
use super::programs::{HEAD, Program, main, program};
use super::*;

const W: &str =
    "namespace other { struct W {}; constexpr bool operator<(W, int) { return true; } }\n";
const CLASS: &str =
    "template <class T> struct S { static_assert(T{} < 1); static constexpr int v = 5; };";

fn arrives(own: &str, dep: &str, body: &str) -> Program {
    program([
        main(body),
        (
            "own.h",
            format!(
                "{HEAD}#include \"dep/other.h\"\nnamespace $NS {{
struct K {{ int k = 0; }}; constexpr bool operator<(K a, K b) {{ return a.k < b.k; }}
{own}
}}\n#include \"dep/t.h\"\n"
            ),
        ),
        (
            "dep/other.h",
            format!(
                "{HEAD}namespace other {{
inline int count = 0;
template <class T> struct Reg {{ static int r; }};
template <class T> int Reg<T>::r = (count = count * 2 + (int)sizeof(T));
template <class T> struct Ch {{ using c = char; }};
inline int get() {{ return count; }}
}}\n"
            ),
        ),
        ("dep/t.h", format!("{HEAD}{dep}\n")),
    ])
}

/// The candidate that arrives, or leaves, fails in the substitution: its
/// attempt is in one image only and the assertion holds its place.
#[test]
fn zz_wp782_a_failed_candidate_that_arrives_or_leaves_is_published() {
    let own = "template <class T, class U = typename T::nope> constexpr bool operator<(T, long) { return true; }";
    for ns in ["acme", "legacy"] {
        let dep = format!("{W}namespace {ns} {{ {CLASS} }}");
        let program = arrives(own, &dep, &format!("return {ns}::S<other::W>::v + K().k;"));
        for standard in ["c++17", "c++23"] {
            for mode in MODES {
                program.ran_in(&format!("failed-{ns}"), standard, mode).publishes(5);
            }
        }
    }
}

/// `Reg<char>` is instantiated in both images, and earlier in the second: its
/// initializer then runs first. The order is unspecified
/// ([basic.start.dynamic]/1), and WP-631 leaves it open for a function too.
#[test]
fn zz_wp782_known_limit_an_operand_can_change_the_order_of_start_up() {
    let candidate =
        "template <class T, bool = (&other::Reg<typename other::Ch<T>::c>::r != nullptr)>
constexpr bool operator<(T, long) { return true; }";
    let operand = "template <class T> constexpr auto make(int, T) { return (char)(&other::Reg<char>::r != nullptr); }";
    let w = W.replace("(W, int)", "(W, long)");
    let body = |zero: &str| {
        format!(
            "int z = {zero}; int *a = &other::Reg<int>::r, *b = &other::Reg<char>::r;
return z + other::get() + K().k + (a == b);"
        )
    };
    let class = CLASS.replace("v = 5", "v = 0");
    let arr =
        "template <class A, unsigned long N> struct Arr { static constexpr bool ok = N == 1; };
template <class T> constexpr char make(T, long) { return 1; }";
    let sized = class.replace("T{} < 1", "T{} < 1 && Arr<char, sizeof(make(1, 1))>::ok");
    for (name, own, dep, zero) in [
        (
            "function",
            candidate,
            format!(
                "{w}namespace acme {{ template <class T> constexpr int f() {{ return T{{}} < 1 ? 0 : 1; }} }}"
            ),
            "acme::f<other::W>()",
        ),
        (
            "assertion",
            candidate,
            format!("{w}namespace acme {{ {class} }}"),
            "acme::S<other::W>::v",
        ),
        ("operand", operand, format!("namespace acme {{ {arr} {sized} }}"), "acme::S<int>::v"),
    ] {
        let program = arrives(own, &dep, &body(zero));
        for mode in MODES {
            let ran = program.ran_in(&format!("order-{name}"), "c++17", mode);
            println!("{name} {mode:?}: {:?} -> {:?}", ran.before, ran.after);
            assert_eq!(
                (&ran.before[..], ran.after.as_deref()),
                (&[9, 9][..], Some(&[6, 6][..])),
                "{name}"
            );
        }
    }
}
