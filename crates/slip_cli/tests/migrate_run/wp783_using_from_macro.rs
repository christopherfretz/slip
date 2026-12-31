//! WP-783 (`spec/verify.md` §2.1). `namespace legacy { ENABLE(); }`, where a
//! read-only header has the macro and its body is using-declarations: LLVM's
//! `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()`. After the move the verify stage
//! took the using-declarations for the dependency's and refused each reader.
use super::back_out;
use super::one_pass::by_digest;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;

/// The two ways to run, the engine first.
const MODES: [(&str, &str, &[&str]); 2] =
    [("engine", "40", &["--judged-control"]), ("ladders", "20", &["--site-ladders"])];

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
    let _judge = by_digest();
    let full = format!("{BITS}namespace acme {{ ENABLE(); }}\n");
    published("empty", MAIN, &[("dep/d.h", BITS), ("l.h", HEADER)], 7);
    published("full", MAIN, &[("dep/d.h", &full), ("l.h", HEADER)], 7);
}

#[test]
fn wp783_the_same_in_a_nested_namespace() {
    let _judge = by_digest();
    let n = format!("{BITS}namespace acme {{ ENABLE(); namespace n {{ int d(); }} }}\n");
    let full = format!("{BITS}namespace acme {{ ENABLE(); namespace n {{ ENABLE(); }} }}\n");
    for (tag, dep) in [("n-empty", BITS), ("n-there", &n), ("n-full", &full)] {
        published(tag, MAIN_N, &[("dep/d.h", dep), ("l.h", HEADER_N)], 7);
    }
}

/// An owned file opens the destination with the same macro. The call moves, and
/// where the other opening is in the same file, that file stays as it is.
#[test]
fn wp783_an_owned_file_that_opens_the_destination_with_the_same_macro() {
    let _back_out = back_out::back_out();
    let dep = "#pragma once
namespace lib { inline int f(long) { return 1; } }\n#define ENABLE() using ::lib::f\n";
    let old = "#pragma once\n#include \"dep/d.h\"\nnamespace acme { ENABLE(); }\n";
    let apart = "#pragma once\n#include \"k.h\"\nnamespace legacy { ENABLE(); }\n";
    let both = format!("{old}namespace legacy {{ ENABLE(); }}\n");
    for standard in ["c++17", "c++23"] {
        for (tag, header, edited) in [("own", &*both, 1), ("own-apart", apart, 2)] {
            let extra = [("dep/d.h", dep), ("k.h", old), ("l.h", header)];
            let run = migrate(tag, 0, standard, MAIN_F, &extra);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            let files = run.patch.lines().filter(|line| line.starts_with("+++ ")).count();
            assert_eq!(files, edited, "{tag}: {}", run.patch);
            same_value(standard, &run.root, &run.summary, 1);
        }
    }
}

/// STAYS REFUSED: the destination has a function that the call selects.
#[test]
fn wp783_a_better_overload_in_the_destination_is_not_published() {
    let _back_out = back_out::back_out();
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
    for (tag, main, dep, second) in [
        ("overload", MAIN_F, &*here, "#pragma once\n"),
        ("later", &main_later, dep, later),
        // The call is the dependency's own.
        ("theirs", calls, both, user),
    ] {
        refused(tag, main, &[("dep/d.h", dep), ("dep/e.h", second), ("l.h", HEADER)], 1);
    }
}

/// Not published in any way, and the program returns `value`.
fn refused(tag: &str, main: &str, extra: &[(&str, &str)], value: i32) {
    for standard in ["c++17", "c++23"] {
        for mode in 0..MODES.len() {
            let run = migrate(tag, mode, standard, main, extra);
            assert_eq!(run.stop(), "base_verified", "{tag} {mode}: {:?}", run.summary);
            assert!(run.patch.is_empty(), "{tag} {mode}: {}", run.patch);
            same_value(standard, &run.root, &run.summary, value);
        }
    }
}

/// The macro's body says `bits::f`, and in `acme` that is another function. The
/// using-declaration cannot move. The engine tries the call as `::legacy::f(1)`
/// (WP-896), but in that image `legacy` has no `f`, so `go` stays with it.
#[test]
fn wp783_a_name_relative_to_where_the_macro_stands_is_not_published() {
    let _back_out = back_out::back_out();
    let dep = "#pragma once
namespace acme { namespace bits { inline int f(int) { return 2; } } }
namespace bits { inline int f(int) { return 1; } }\n#define ENABLE() using bits::f\n";
    refused("relative", MAIN_F, &[("dep/d.h", dep), ("l.h", HEADER)], 1);
}

/// No macro here. `using namespace legacy;` is rewritten to `acme`, where a better
/// `z` waits: that image returns 10 for 3. The right image has the call as `::z(1)`.
/// The engine writes that (WP-964). In the argument of a macro the planner offers no other
/// spelling of `z`, so the engine has none to write (WP-896).
#[test]
fn wp783_a_rewritten_directive_that_changes_a_call_is_not_published() {
    let _back_out = back_out::back_out();
    let dep = "#pragma once\n#define NAME(X) X
namespace acme { inline int z(int) { return 9; } }\ninline int z(long) { return 2; }\n";
    let header =
        "#pragma once\n#include \"dep/d.h\"\nnamespace legacy { inline int s() { return 1; } }\n";
    let main =
        "#include \"l.h\"\nusing namespace legacy;\nint main() { return NAME(z)(1) + s(); }\n";
    let files = [("dep/d.h", dep), ("l.h", header)];
    refused("directive", main, &files, 3);
    let main = main.replace("NAME(z)", "z");
    for standard in ["c++17", "c++23"] {
        // The mode of the judged engine.
        let run = migrate("directive-path", 0, standard, &main, &files);
        assert_eq!(run.stop(), "refusal_free", "{standard}: {:?}", run.summary);
        assert!(run.patch.contains("return ::z(1) + s();"), "{standard}: {}", run.patch);
        same_value(standard, &run.root, &run.summary, 3);
    }
}

const KEPT: &str =
    "#include \"l.h\"\nusing namespace legacy;\nint main() { return old() + mv(); }\n";
const KEPT_HEADER: &str = "#pragma once\n#include \"dep/d.h\"\n\
                           namespace legacy { inline int mv() { return 1; } }\n";

/// The dependency has a part of `legacy`, so `using namespace legacy;` is kept and one
/// for `acme` is written beside it. The names found through them are the same entities
/// after the move, so verify has no row, and the image is published. The kept directive
/// alone, whose pair of rows WP-492 clears, is in `wp492_directives.rs`.
#[test]
fn wp783_a_kept_directive_is_published() {
    let _judge = by_digest();
    let dep = "#pragma once
namespace legacy { inline int old() { return 4; } }\nnamespace acme { struct Z {}; }\n";
    for standard in ["c++17", "c++23"] {
        for mode in 0..MODES.len() {
            let run =
                migrate("kept", mode, standard, KEPT, &[("dep/d.h", dep), ("l.h", KEPT_HEADER)]);
            let both = "+using namespace legacy; using namespace ::acme;\n";
            assert!(run.patch.contains(both), "{mode} {standard}: {} {}", run.stop(), run.patch);
            same_value(standard, &run.root, &run.summary, 5);
        }
    }
}

/// LIMIT, older than this package: the dependency opens `legacy` with nothing in it.
/// That keeps the file with `using namespace legacy;` from moving in the older loops. The
/// judged engine writes the call in full (WP-1045).
#[test]
fn wp783_limit_an_empty_opening_of_the_dependency_stops_a_directive() {
    let _back_out = back_out::back_out();
    let dep = "#pragma once\nnamespace legacy {}\nnamespace acme { struct Z {}; }\n";
    let main = KEPT.replace("old() + ", "");
    for standard in ["c++17", "c++23"] {
        for mode in 0..MODES.len() {
            let files = [("dep/d.h", dep), ("l.h", KEPT_HEADER)];
            let run = migrate("opened", mode, standard, &main, &files);
            if mode == 0 {
                assert_eq!(run.stop(), "refusal_free", "{standard}: {:?}", run.summary);
                assert!(
                    run.patch.contains("+int main() { return acme::mv(); }\n"),
                    "{standard}: {}",
                    run.patch
                );
                same_value(standard, &run.root, &run.summary, 1);
                continue;
            }
            assert_eq!(run.stop(), "base_verified", "{mode} {standard}: {:?}", run.summary);
            assert_eq!(run.side("movers").len(), 0, "{mode} {standard}: {:?}", run.summary);
            assert!(run.patch.is_empty(), "{mode} {standard}: {}", run.patch);
            same_value(standard, &run.root, &run.summary, 1);
        }
    }
}
