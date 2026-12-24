//! WP-783 (`spec/verify.md` §2.1). `namespace legacy { ENABLE(); }`, where a
//! read-only header has the macro and its body is using-declarations: LLVM's
//! `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()`. After the move the verify stage
//! took the using-declarations for the dependency's and refused each reader.
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::*;

/// The three ways to run, the engine first.
const MODES: [(&str, &str, &[&str]); 3] = [
    ("engine", "40", &["--closed-world", "--judged-control"]),
    ("ladders", "20", &["--closed-world", "--site-ladders"]),
    ("ordinary", "", &["--closed-world"]),
];

/// `|` and `&` for each enumeration that asks for them.
const BITS: &str = "#pragma once
namespace acme { namespace bits {
template <class E> struct is_b { static constexpr bool v = false; };
template <class E, bool = is_b<E>::v> struct en {};
template <class E> struct en<E, true> { using t = E; };
template <class E, class T = typename en<E>::t> E operator|(E a, E b) {
  return static_cast<E>(int(a) | int(b)); }
template <class E, class T = typename en<E>::t> E operator&(E a, E b) {
  return static_cast<E>(int(a) & int(b)); }
} }
#define ENABLE() using ::acme::bits::operator|; using ::acme::bits::operator&
";
const HEADER: &str = "#pragma once\n#include \"dep/d.h\"\nnamespace legacy { ENABLE(); }\n";
const HEADER_N: &str =
    "#pragma once\n#include \"dep/d.h\"\nnamespace legacy { namespace n { ENABLE(); } }\n";
const MAIN: &str = "#include \"l.h\"
namespace legacy { enum class F { A = 1, B = 2, C = 4 }; int use(F f) { return int(f); } }
template <> struct acme::bits::is_b<legacy::F> { static constexpr bool v = true; };
namespace legacy { int go() { return use(F::A | F::B | F::C); } }
int main() { return legacy::go(); }
";
const MAIN_N: &str = "#include \"l.h\"
namespace legacy { namespace n {
enum class F { A = 1, B = 2, C = 4 }; int use(F f) { return int(f); } } }
template <> struct acme::bits::is_b<legacy::n::F> { static constexpr bool v = true; };
namespace legacy { namespace n { int go() { return use(F::A | F::B | F::C); } } }
int main() { return legacy::n::go(); }
";
const MAIN_F: &str = "#include \"l.h\"
namespace legacy { int go() { return f(1); } }\nint main() { return legacy::go(); }\n";

fn migrate(tag: &str, mode: usize, standard: &str, main: &str, extra: &[(&str, &str)]) -> Run {
    let (name, rounds, options) = MODES[mode];
    let tag = format!("wp783-{tag}-{name}-{standard}");
    migrate_limited(rounds, &[&format!("-std={standard}")], &tag, main, extra, "", options)
}

/// Published in each way, and all of it moves.
fn published(tag: &str, main: &str, extra: &[(&str, &str)], value: i32) {
    for standard in ["c++17", "c++23"] {
        for mode in 0..MODES.len() {
            let run = migrate(tag, mode, standard, main, extra);
            assert_eq!(run.stop(), "refusal_free", "{tag} {mode}: {:?}", run.summary);
            assert_eq!(run.side("stayers").len(), 0, "{tag} {mode}: {:?}", run.summary);
            let edited = run.patch.lines().filter(|line| line.starts_with("+++ ")).count();
            assert_eq!(edited, 2, "{tag} {mode}: {}", run.patch);
            assert!(!run.patch.contains("+using"), "{tag} {mode}: {}", run.patch);
            same_value(standard, &run.root, &run.summary, value);
        }
    }
}

#[test]
fn wp783_using_declarations_of_a_read_only_macro_move() {
    let full = format!("{BITS}namespace acme {{ ENABLE(); }}\n");
    published("empty", MAIN, &[("dep/d.h", BITS), ("l.h", HEADER)], 7);
    published("full", MAIN, &[("dep/d.h", &full), ("l.h", HEADER)], 7);
}

#[test]
fn wp783_the_same_in_a_nested_namespace() {
    let n = format!("{BITS}namespace acme {{ ENABLE(); namespace n {{ int d(); }} }}\n");
    let full = format!("{BITS}namespace acme {{ ENABLE(); namespace n {{ ENABLE(); }} }}\n");
    for (tag, dep) in [("n-empty", BITS), ("n-there", &n), ("n-full", &full)] {
        published(tag, MAIN_N, &[("dep/d.h", dep), ("l.h", HEADER_N)], 7);
    }
}

/// STAYS REFUSED: the destination has a function that the call selects.
#[test]
fn wp783_a_better_overload_in_the_destination_is_not_published() {
    let dep = "#pragma once
namespace acme { namespace bits { inline int f(long) { return 1; } } }
#define ENABLE() using ::acme::bits::f\n";
    let here = format!("{dep}namespace acme {{ inline int f(int) {{ return 2; }} }}\n");
    let later = "#pragma once\nnamespace acme { inline int f(int) { return 2; } }\n";
    let main_later = MAIN_F.replace("l.h\"\n", "l.h\"\n#include \"dep/e.h\"\n");
    let user = "#pragma once\nnamespace acme { inline int d() { return f(1); } }\n";
    let both = "#pragma once
namespace acme { namespace bits { inline int f(int) { return 2; } }
inline int f(long) { return 1; } }\n#define ENABLE() using ::acme::bits::f\n";
    let calls = "#include \"l.h\"\n#include \"dep/e.h\"\nint main() { return acme::d(); }\n";
    for standard in ["c++17", "c++23"] {
        for mode in 0..MODES.len() {
            for (tag, main, dep, second) in [
                ("overload", MAIN_F, &*here, "#pragma once\n"),
                ("later", &main_later, dep, later),
                // The call is the dependency's own.
                ("theirs", calls, both, user),
            ] {
                let extra = [("dep/d.h", dep), ("dep/e.h", second), ("l.h", HEADER)];
                let run = migrate(tag, mode, standard, main, &extra);
                assert_eq!(run.stop(), "base_verified", "{tag} {mode}: {:?}", run.summary);
                assert!(run.patch.is_empty(), "{tag} {mode}: {}", run.patch);
                same_value(standard, &run.root, &run.summary, 1);
            }
        }
    }
}

/// The macro's body says `bits::f`, and in `acme` that is another function.
/// The using-declaration stays where it is. The engine moves only `go`.
#[test]
fn wp783_a_name_relative_to_where_the_macro_stands_does_not_move() {
    let dep = "#pragma once
namespace acme { namespace bits { inline int f(int) { return 2; } } }
namespace bits { inline int f(int) { return 1; } }\n#define ENABLE() using bits::f\n";
    for standard in ["c++17", "c++23"] {
        for mode in 0..MODES.len() {
            let run =
                migrate("relative", mode, standard, MAIN_F, &[("dep/d.h", dep), ("l.h", HEADER)]);
            let stop = if mode == 0 { "refusal_free" } else { "base_verified" };
            assert_eq!(run.stop(), stop, "{mode}: {:?}", run.summary);
            assert!(!run.patch.contains("+++ l.h"), "{mode}: {}", run.patch);
            same_value(standard, &run.root, &run.summary, 1);
        }
    }
}

/// `using namespace legacy;` is rewritten to `acme`, where a better `z` waits.
/// The engine writes the call as `::z(1)` in a second judgment.
#[test]
fn wp783_a_rewritten_directive_does_not_change_a_call() {
    let dep = "#pragma once
namespace acme { inline int z(int) { return 9; } }\ninline int z(long) { return 2; }\n";
    let header =
        "#pragma once\n#include \"dep/d.h\"\nnamespace legacy { inline int s() { return 1; } }\n";
    let main = "#include \"l.h\"\nusing namespace legacy;\nint main() { return z(1) + s(); }\n";
    for standard in ["c++17", "c++23"] {
        for mode in 0..MODES.len() {
            let run =
                migrate("directive", mode, standard, main, &[("dep/d.h", dep), ("l.h", header)]);
            let stop = if mode == 0 { "refusal_free" } else { "base_verified" };
            assert_eq!(run.stop(), stop, "{mode}: {:?}", run.summary);
            assert_eq!(run.patch.contains("::z(1)"), mode == 0, "{mode}: {}", run.patch);
            same_value(standard, &run.root, &run.summary, 3);
        }
    }
}
