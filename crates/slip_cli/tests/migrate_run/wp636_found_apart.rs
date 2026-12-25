//! WP-636. A function that argument-dependent lookup found and the class it was
//! found through do not stay on one side of the move. Only a template of
//! another library calls the function, so no unit is named, and the judged
//! control keeps everything of the file, or all that the file reads. Only if the
//! function stays and the class would move, the class alone stays (WP-726).
//!
//! KNOWN LOSS, WP-702: if the file declares both and the function would move
//! without its class, more is published with one of them kept. The first test
//! has that policy line.
//!
//! The programs are `hash_template`, `eq_base`, `lt_conv`, `std_swap` and
//! `class_moves` of `derived_rows/standard_library.txt`, and `w_independent` of
//! `derived_rows/lookup_records.txt` (WP-609), which says what each mode
//! publishes. Here is what stays, and what a policy publishes.
use super::wp438_judge::run_with_standard;
use super::wp636_stays::{answered, causes, same_value};
use super::*;

/// The program, its policy, how many movers its file holds, and what a policy
/// has to keep for the others to move.
const PROGRAMS: [(&str, &str, u64, &str, &str); 4] = [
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
];

/// A policy line keeps the operator.
const CLASS_MOVES: &str = "#include <utility>
namespace base { struct B { int k = 0; }; inline bool operator==(const B &, const B &) { return true; } }
namespace llvm::sys::class_moves {
struct Arg : base::B { int v = 0; };
inline bool operator==(const Arg &a, const Arg &b) { return a.k == b.k && a.v == b.v; }
bool right() { Arg a, b; a.v = 1; b.v = 2; return !(std::make_pair(a, 1) == std::make_pair(b, 1)); }
}
int main() { return llvm::sys::class_moves::right() ? 7 : 50; }
";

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
    let root = test_root(&format!("wp636-apart-{tag}-{standard}"));
    let options = ["--judged-control", "--from", "llvm::sys", "--to", "llvm::msys"];
    let summary = run_with_standard(&root, "", main, policy, files, &options, standard);
    (root, summary)
}

fn movers(summary: &Value) -> Option<u64> {
    get_u64(get_field(summary, "stayer_census").unwrap(), "movers")
}

/// The whole file is held back. The difference is named, not the deduction in
/// the library that has no digest in either image.
#[test]
fn wp636_known_loss_a_function_and_its_class_apart_hold_back_a_whole_file() {
    for (name, policy, held, kept, main) in PROGRAMS {
        for standard in ["c++20", "c++23"] {
            let policy = &format!("{policy}\n");
            let (root, summary) = run(name, standard, policy, main, &[]);
            assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{name}");
            let [all] = &causes(&root, &summary)[..] else { panic!("{name}: {summary:?}") };
            let names = all.strip_prefix("finding: DerivedChanged: all of m.cpp: ").unwrap();
            assert_eq!(names.split("; ").count() as u64, held, "{name}: {all}");
            same_value(standard, &root, &summary, 7);

            let policy = &format!("{policy}stay llvm::sys::{name}::{kept}\n");
            let (root, summary) = run(&format!("{name}-cured"), standard, policy, main, &[]);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{name}");
            assert_eq!(movers(&summary), Some(held - 1), "{name}");
            same_value(standard, &root, &summary, 7);
        }
    }
}

/// The operator stays, and the class that it is found through could move. The
/// class stays too, for that reason, and the caller moves.
#[test]
fn wp636_a_class_stays_with_the_operator_that_is_found_through_it() {
    let policy = "stay llvm::sys::class_moves::operator==\n";
    for standard in ["c++20", "c++23"] {
        let (root, summary) = run("class_moves", standard, policy, CLASS_MOVES, &[]);
        let stays = ["adl_reach_lost: llvm::sys::class_moves::Arg"];
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        assert_eq!(causes(&root, &summary), stays);
        assert_eq!(movers(&summary), Some(1));
        same_value(standard, &root, &summary, 7);
    }
}

/// The function that is found is in a header, and the rejected file has no
/// mover of its own. All that it reads stays, which is that function, and the
/// independent file moves.
#[test]
fn wp636_a_function_of_a_header_that_is_found_after_the_move_stays() {
    let files = [("a.h", W_HEADER), ("a.cpp", W_OTHER)];
    for standard in ["c++20", "c++23"] {
        let (root, summary) = run("header", standard, "", W_MAIN, &files);
        let first = ["m.cpp: finding: DerivedChanged"];
        let stays = "finding: DerivedChanged: all that m.cpp reads: \
                     llvm::sys::w_independent::f(const llvm::msys::w_independent::E &)";
        answered(&root, &summary, &first, "refusal_free", &[stays]);
        assert_eq!(movers(&summary), Some(1));
        same_value(standard, &root, &summary, 7);
    }
}
