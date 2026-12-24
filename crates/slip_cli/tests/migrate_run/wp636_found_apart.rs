//! WP-702 (`spec/landed/migrate/WP-702.md`). A function that argument-dependent
//! lookup finds and the class it is found through do not stay on one side of
//! the move. Only a template of another library calls the function, so the
//! rejection names no unit. One of the two stays, and the rest is published.
//! With WP-636 alone the whole file was held back, or nothing was proposed.
//!
//! The programs are COPIES of `hash_template`, `eq_base`, `lt_conv`, `std_swap`
//! and `class_moves` in `derived_rows/standard_library.txt`, and of
//! `w_independent` in `derived_rows/lookup_records.txt` (WP-609). A tree that
//! has those files does not need this one.
use super::wp438_judge::run_with_standard;
use super::wp636_stays::{causes, same_value};
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// The program, its policy, how many movers its file holds, and what stays.
const PROGRAMS: [(&str, &str, u64, &str, &str); 5] = [
    (
        "hash_template",
        "",
        3,
        "hash_value",
        "namespace gen { template <class X> int hash_value(const X &) { return 0; } template <class X> int get(const X &x) { return hash_value(x); } }
namespace llvm::sys::hash_template {
struct Arg { int v = 0; void print() const; };
inline int hash_value(const Arg &a) { return a.v; }
void show(const Arg &a) { if (false) a.print(); }
bool right() { Arg a; a.v = 1; return gen::get(a) == 1; }
}
int main() { return llvm::sys::hash_template::right() ? 7 : 50; }
",
    ),
    (
        "eq_base",
        "",
        3,
        "operator==",
        "#include <utility>
namespace base { struct B { int k = 0; }; inline bool operator==(const B &, const B &) { return true; } }
namespace llvm::sys::eq_base {
struct Arg : base::B { int v = 0; void print() const; };
inline bool operator==(const Arg &a, const Arg &b) { return a.k == b.k && a.v == b.v; }
void show(const Arg &a) { if (false) a.print(); }
bool right() { Arg a, b; a.v = 1; b.v = 2; return !(std::make_pair(a, 1) == std::make_pair(b, 1)); }
}
int main() { return llvm::sys::eq_base::right() ? 7 : 50; }
",
    ),
    (
        "lt_conv",
        "",
        3,
        "operator<",
        "#include <set>
namespace llvm::sys::lt_conv {
struct Arg { int v = 0; int k = 0; operator int() const { return k; } void print() const; };
inline bool operator<(const Arg &a, const Arg &b) { return a.v < b.v; }
void show(const Arg &a) { if (false) a.print(); }
bool right() { Arg a, b; a.v = 1; b.v = 2; return std::set<Arg>{a, b}.size() == 2; }
}
int main() { return llvm::sys::lt_conv::right() ? 7 : 50; }
",
    ),
    (
        "std_swap",
        "stay llvm::sys::std_swap::Arg",
        3,
        "swap",
        "#include <utility>
namespace llvm::sys::std_swap {
struct Arg { int v = 0; };
inline int swaps = 0;
inline void swap(Arg &a, Arg &b) { int t = a.v; a.v = b.v; b.v = t; ++swaps; }
int right() { std::pair<Arg, int> a, b; a.swap(b); return swaps == 1 ? 7 : 50; }
}
int main() { return llvm::sys::std_swap::right(); }
",
    ),
    (
        "class_moves",
        "stay llvm::sys::class_moves::operator==",
        2,
        "Arg",
        "#include <utility>
namespace base { struct B { int k = 0; }; inline bool operator==(const B &, const B &) { return true; } }
namespace llvm::sys::class_moves {
struct Arg : base::B { int v = 0; };
inline bool operator==(const Arg &a, const Arg &b) { return a.k == b.k && a.v == b.v; }
bool right() { Arg a, b; a.v = 1; b.v = 2; return !(std::make_pair(a, 1) == std::make_pair(b, 1)); }
}
int main() { return llvm::sys::class_moves::right() ? 7 : 50; }
",
    ),
];

const W_HEADER: &str = "#pragma once
namespace llvm { namespace msys { namespace w_independent { struct E { int v; }; template<class T> inline int f(const T&) { return 7; } } } namespace sys { namespace w_independent { inline int f(const msys::w_independent::E&) { return 50; } } } }
template<class T> int h(T x) { return f(x); }
";
const W_OTHER: &str = "namespace llvm { namespace sys { namespace w_independent { inline int spare() { return 3; } } } }
int a() { return llvm::sys::w_independent::spare(); }
";
const W_MAIN: &str = "#include \"a.h\"
int a();
int g() { return h(llvm::msys::w_independent::E{}) + a() - 3; }
int main() { return g(); }
";

fn run(
    tag: &str,
    standard: &str,
    policy: &str,
    main: &str,
    files: &[(&str, &str)],
) -> (case_scratch::Scratch, Value) {
    let root = test_root(&format!("wp702-library-{tag}-{standard}"));
    let options =
        ["--judged-control", "--closed-world", "--from", "llvm::sys", "--to", "llvm::msys"];
    let summary = run_with_standard(&root, "", main, policy, files, &options, standard);
    (root, summary)
}

fn movers(summary: &Value) -> Option<u64> {
    get_u64(get_field(summary, "stayer_census").unwrap(), "movers")
}

/// The rejection has a difference in the library alone. The survey has the
/// lookup at its place, and the function stays, or the class if the function
/// stays already.
#[test]
fn wp702_a_function_that_a_library_finds_stays_with_its_class() {
    for (name, policy, held, kept, main) in PROGRAMS {
        for standard in STANDARDS {
            let (root, summary) = run(name, standard, &format!("{policy}\n"), main, &[]);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{name}");
            let [stay] = &causes(&root, &summary)[..] else { panic!("{name}: {summary:?}") };
            let unit = stay.strip_prefix("lookup_apart: llvm::sys::").unwrap();
            let unit = unit.strip_prefix(name).unwrap().strip_prefix("::").unwrap();
            assert!(!unit.contains("; "), "{name}: {stay}");
            assert_eq!(unit.split_once('(').map_or(unit, |(name, _)| name), kept, "{name}");
            assert_eq!(movers(&summary), Some(held - 1), "{name}");
            same_value(standard, &root, &summary, 7);
        }
    }
}

/// The function gets into the lookup only by the move: its class is in the
/// destination already. So the survey has no broken lookup. The difference
/// names the function, which is in a header. The rejected file has no mover of
/// its own, and the independent file is published.
#[test]
fn wp702_a_function_that_only_the_move_brings_into_a_lookup_stays() {
    let files = [("a.h", W_HEADER), ("a.cpp", W_OTHER)];
    for standard in STANDARDS {
        let (root, summary) = run("header", standard, "", W_MAIN, &files);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        let stay = "found_after_the_move: \
                    llvm::sys::w_independent::f(const llvm::msys::w_independent::E &)";
        assert_eq!(causes(&root, &summary), [stay]);
        assert_eq!(movers(&summary), Some(1));
        same_value(standard, &root, &summary, 7);
    }
}
