//! WP-760. The destination namespace is dense: a read-only header has
//! unconstrained hooks and operators in it already, or the names that move.
//! No program here is about a name that the mover's file finds before the move
//! too: what is found after it is new.
//!
//! The judged control comes first. The other modes have one row where they end
//! in another way. Every program returns the same value with Clang 19 and
//! GCC 13, in the sources and in the image, unless its test says otherwise.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{LADDERS, Run, migrate_values};
use super::wp584_compilers::{code_at, published};
use super::*;
use std::collections::BTreeSet;

const ALL: [&str; 3] = ["c++17", "c++20", "c++23"];
const NEW: [&str; 2] = ["c++20", "c++23"];
const ENGINE: &[&str] = &["--judged-control"];
const ORDINARY: &[&str] = &[];

/// Hooks for every type. Each of them does what gives 7.
const HOOKS: &str = "#pragma once
namespace acme {
template <class T> constexpr bool operator==(const T &, const T &) { return false; }
template <class O, class T> O &operator<<(O &o, const T &) { o.n = 7; return o; }
inline int seven[1] = {7};
template <class T> const int *begin(const T &) { return seven; }
template <class T> const int *end(const T &) { return seven + 1; }
template <class T> void swap(T &a, T &) { a.v = 7; }
template <class T> int to_string(const T &) { return 7; }
}
";

/// The program's own hooks take an `X`. Each of them does what gives 1.
const OWN: &str = "namespace legacy {
struct B { int v = 0; };
struct R : B {};
struct Out { int n = 0; };
inline bool operator==(const X &, const X &) { return true; }
inline Out &operator<<(Out &o, const X &) { o.n = 1; return o; }
inline int one[1] = {1};
inline const int *begin(const X &) { return one; }
inline const int *end(const X &) { return one + 1; }
inline void swap(X &a, X &) { a.v = 1; }
inline int to_string(const X &) { return 1; }
}
";

/// One line for each use of a hook with an `R`.
const USES: [&str; 5] = [
    "int equal(R r) { return r == r ? 1 : 7; }",
    "int shift(R r) { legacy::Out o; o << r; return o.n; }",
    "int range(R r) { int s = 0; for (int i : r) s += i; return s; }",
    "int swapped(R r) { swap(r, r); return r.v; }",
    "int text(R r) { return to_string(r); }",
];
const CALLS: &str = "equal(R()) + shift(R()) + range(R()) + swapped(R()) + text(R())";

/// It has nothing to do with the hooks, and is in a file of its own.
const APART: &str =
    "namespace legacy { struct Zed { int v = 1; }; int zed() { return Zed().v; } }\n";

/// The uses of the hooks are in functions that move, or in templates that do
/// not. `after` says that the hooks of the destination are read after them.
fn hooks(own: &str, templates: bool, after: bool) -> String {
    let own = OWN.replace("X &", &format!("{own} &"));
    let uses: String = USES
        .iter()
        .map(|line| {
            if templates {
                format!("template <class R> {line}\n")
            } else {
                format!("inline {line}\n")
            }
        })
        .collect();
    let program = if templates {
        format!("{own}{uses}namespace legacy {{\ninline int all() {{ return {CALLS}; }}\n}}\n")
    } else {
        format!("{own}namespace legacy {{\n{uses}inline int all() {{ return {CALLS}; }}\n}}\n")
    };
    let read = "#include \"dep/d.h\"\n";
    let [first, second] = if after { [&*program, read] } else { [read, &program] };
    format!("{first}{second}int main() {{ return legacy::all(); }}\n")
}

/// What the image returns with GCC 13, or `None` if it does not build.
type ByGcc = Option<i32>;

/// GCC 13, or the default GCC where that is not installed.
fn gcc() -> std::process::Command {
    oracle::find_subject(&["g++-13"])
        .map_or_else(|| proc::program("g++"), |gcc| built::with_linker(&gcc))
}

/// Runs a program that returns `value`, and `after` from the image: what Clang
/// says of it, and what GCC says.
fn run(
    tag: &str,
    standard: &str,
    mode: &[&str],
    main: &str,
    extra: &[(&str, &str)],
    value: i32,
    after: (i32, ByGcc),
) -> Run {
    let at = format!("wp760-{tag}-{standard}{}", mode.concat());
    let (run, codes) = migrate_values(standard, &at, main, extra, "", mode, None);
    let [before, image] = codes.map(|(code, _)| code);
    assert_eq!((before, image), (value, after.0), "{at}: {}", run.patch);
    // The units beside `m.cpp` that it needs. They do not move, or all of
    // them does and `m.cpp` is as it was.
    let link = |file: &Path| {
        let mut gcc = gcc();
        for (name, _) in extra.iter().filter(|(name, _)| name.ends_with(".cpp")) {
            gcc.arg(run.root.join("src").join(name));
        }
        (gcc, file.to_owned())
    };
    let (compiler, main) = link(&run.root.join("src/m.cpp"));
    assert_eq!(code_at(standard, &run.root, compiler, &main), Some(value), "{at}, GCC");
    if run.patch.contains("/m.cpp") || run.patch.contains(" m.cpp") {
        let (mut compiler, main) = link(&published(&run.root));
        if let Some(by_gcc) = after.1 {
            assert_eq!(code_at(standard, &run.root, compiler, &main), Some(by_gcc), "{at}, GCC");
        } else {
            compiler.arg(format!("-std={standard}")).arg("-w").arg("-fsyntax-only");
            let out = compiler.arg("-I").arg(run.root.join("src")).arg(main).output().unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success() && said.contains("is ambiguous"), "{at}, GCC: {said}");
        }
    }
    run
}

fn moves(run: &Run, movers: usize, stayers: usize, tag: &str) {
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    let sides = [run.side("movers").len(), run.side("stayers").len()];
    assert_eq!(sides, [movers, stayers], "{tag}: {:?}", run.summary);
}

/// The engine publishes nothing, and its rows name each line of `main` that
/// has one of the `texts`, and no other. Each finding is of this `kind`.
fn rejected(run: &Run, main: &str, kind: &str, texts: &[&str]) {
    assert_eq!(run.stop(), "rejected", "{:?}", run.summary);
    assert!(run.patch.is_empty() && run.side("movers").is_empty(), "{}", run.patch);
    let control = report(&run.summary).get("judged_control").unwrap();
    let [reader] = rows(control.get("unpublished").unwrap(), "readers") else {
        panic!("{control:?}")
    };
    let mut lines = BTreeSet::new();
    for evidence in rows(reader, "rows").iter().filter_map(|row| get_field(row, "evidence")) {
        if matches!(evidence, Value::Null) {
            continue;
        }
        assert_eq!(get_str(evidence, "kind"), Some(kind), "{evidence:?}");
        lines.insert(get_u64(evidence.get("pre").unwrap(), "line").unwrap() as usize);
    }
    let named: Vec<_> = lines.iter().map(|line| main.lines().nth(line - 1).unwrap()).collect();
    assert_eq!(named.len(), texts.len(), "{named:?}");
    for text in texts {
        assert!(named.iter().any(|line| line.contains(text)), "{text}: {named:?}");
    }
}

/// The program has its own hooks for exactly the type that moves. They are not
/// templates, so they win against those of the destination as well.
#[test]
fn hooks_for_exactly_the_moved_type_move_with_it() {
    for templates in [false, true] {
        for (standard, after) in ALL.iter().flat_map(|s| [(*s, false), (*s, true)]) {
            let main = hooks("R", templates, after);
            let tag = format!("exact-{templates}-{after}");
            let movers = if templates { 11 } else { 16 };
            let modes = if standard == "c++23" && !after { 3 } else { 1 };
            for mode in &[ENGINE, LADDERS, ORDINARY][..modes] {
                let run = run(&tag, standard, mode, &main, &[("dep/d.h", HOOKS)], 5, (5, Some(5)));
                moves(&run, movers, 0, &tag);
            }
        }
    }
}

/// The program's own hooks take a base of the type that moves. The hooks of
/// the destination fit better, so each use would give 7. The findings name all
/// five uses. Nothing of the program moves then, not even what is in a file
/// without a use: the engine has no unit to hold back. A stay of a rejected
/// unit (WP-636) keeps the movers of the other file moving.
#[test]
fn hooks_for_a_base_of_the_moved_type_hold_the_program_back() {
    for templates in [false, true] {
        let main = hooks("B", templates, false);
        let tag = format!("base-{templates}");
        let extra = [("dep/d.h", HOOKS), ("z.cpp", APART)];
        for standard in ALL {
            let run = run(&tag, standard, ENGINE, &main, &extra, 5, (5, Some(5)));
            rejected(&run, &main, if templates { "DerivedChanged" } else { "Changed" }, &USES);
        }
        let ladders = run(&tag, "c++23", LADDERS, &main, &extra, 5, (5, Some(5)));
        if templates {
            ladders.withheld(&tag);
        } else {
            // The two of the other file.
            moves(&ladders, 2, 16, &tag);
        }
    }
}

/// The uses in functions find the hooks where they are written. If the header
/// of the destination is read later, they find what they found before.
#[test]
fn hooks_that_are_read_after_the_functions_change_nothing() {
    let main = hooks("B", false, true);
    for standard in NEW {
        let run = run("later", standard, ENGINE, &main, &[("dep/d.h", HOOKS)], 5, (5, Some(5)));
        moves(&run, 16, 0, standard);
    }
}

/// KNOWN WRONG, not a wanted result: an ordinary run publishes the image that
/// the engine and the ladders do not. Its publication gate does not count a
/// finding in an instantiation. The owner is WP-609. When its gate counts the
/// row, this run publishes nothing.
#[test]
fn known_wrong_an_ordinary_run_publishes_the_other_hooks_in_templates() {
    let main = hooks("B", true, false);
    let run = run("base", "c++23", ORDINARY, &main, &[("dep/d.h", HOOKS)], 5, (35, Some(35)));
    moves(&run, 11, 0, "ordinary");
}

/// Without a hook of its own a use changes where it goes through a conversion.
#[test]
fn a_use_through_a_conversion_holds_the_program_back() {
    let dep = "#pragma once
namespace acme {
template <class T> constexpr bool operator==(const T &, const T &) { return false; }
struct V { int v; };
inline int size(V) { return 7; }
}
";
    let uses = ["int equal() { return I() == I()", "int call() { return size(R())"];
    let main = format!(
        "#include \"dep/d.h\"
namespace legacy {{
struct I {{ constexpr operator int() const {{ return 1; }} }};
struct R {{ operator acme::V() const {{ return acme::V{{0}}; }} }};
inline int size(...) {{ return 1; }}
inline {} ? 1 : 7; }}
inline {}; }}
}}
int main() {{ return legacy::equal() + legacy::call(); }}
",
        uses[0], uses[1]
    );
    for standard in NEW {
        let run = run("convert", standard, ENGINE, &main, &[("dep/d.h", dep)], 2, (2, Some(2)));
        rejected(&run, &main, "Changed", &uses);
    }
}

/// The built-in comparison of two equal enumerations, the member functions of
/// a class and an array come before the templates of the destination.
#[test]
fn a_type_that_needs_no_hook_moves() {
    let main = "#include \"dep/d.h\"
namespace legacy {
enum E { a = 1, b = 1 };
struct M {
    int d[1] = {1};
    const int *begin() const { return d; }
    const int *end() const { return d + 1; }
};
struct S { int v = 1; };
inline int equal() { return a == b ? 1 : 7; }
inline int member() { M m; int s = 0; for (int i : m) s += i; return s; }
inline int array() { S x[1]; int s = 0; for (S &i : x) s += i.v; return s; }
}
int main() { return legacy::equal() + legacy::member() + legacy::array(); }
";
    for standard in ALL {
        let run = run("no-hook", standard, ENGINE, main, &[("dep/d.h", HOOKS)], 3, (3, Some(3)));
        moves(&run, 6, 0, standard);
    }
}

/// A read-only header defines in the destination what the program defines in
/// `legacy`, and no file reads both. Each file alone would be right, and the
/// program would have two definitions of each. The engine compares the files
/// and names all four, so it publishes nothing. The ladders hold back the
/// four, and the rest moves. So does the engine since the offer of an entity
/// that must not merge (WP-726).
#[test]
fn definitions_that_no_file_reads_together_do_not_merge() {
    let dep = "#pragma once
namespace acme {
inline int g(int) { return 5; }
inline int v = 5;
struct S { int f() { return 5; } };
template <class T> int t(T) { return 5; }
inline int h() { return g(1) + v + S().f() + t(1); }
}
";
    let own = "#pragma once
namespace legacy {
inline int g(int) { return 3; }
inline int v = 3;
struct S { int f() { return 3; } };
template <class T> int t(T) { return 3; }
}
";
    let user = "#include \"own.h\"
int own() { return legacy::g(1) + legacy::v + legacy::S().f() + legacy::t(1); }
";
    let main = "#include \"dep/d.h\"
int own();
int main() { return acme::h() * 10 + own(); }
";
    let extra = [("dep/d.h", dep), ("own.h", own), ("b.cpp", user), ("z.cpp", APART)];
    let value = (5 * 4 * 10 + 3 * 4, Some(5 * 4 * 10 + 3 * 4));
    for standard in ALL {
        let ran = run("merge", standard, ENGINE, main, &extra, value.0, value);
        assert_eq!(ran.stop(), "gate_rejected", "{:?}", ran.summary);
        assert!(ran.patch.is_empty() && ran.side("movers").is_empty(), "{}", ran.patch);
        let control = report(&ran.summary).get("judged_control").unwrap();
        let issues = rows(control.get("unpublished").unwrap(), "issues");
        let mut merged = BTreeSet::new();
        for issue in issues {
            assert_eq!(get_str(issue, "cause"), Some("ownership_merge"), "{issue:?}");
            let line = |side| get_u64(issue.get(side).unwrap(), "line").unwrap();
            assert_eq!(line("made"), line("fixed"), "{issue:?}");
            merged.insert(line("made"));
        }
        assert_eq!((issues.len(), merged), (4, BTreeSet::from([3, 4, 5, 6])), "{control:?}");
    }
    let ladders = run("merge", "c++23", LADDERS, main, &extra, value.0, value);
    moves(&ladders, 2, 4, "ladders");
}

/// A defaulted comparison looks for the comparison of a member, and no text is
/// there for it. The member converts, or a base of it has the operator. The
/// comparisons of the destination fit better, and each result turns round. The
/// engine and the ladders publish nothing.
#[test]
fn a_defaulted_comparison_that_would_find_the_destination_is_not_published() {
    let dep = "#pragma once
#include <compare>
namespace acme {
template <class T> constexpr bool operator==(const T &, const T &) { return false; }
template <class T> constexpr std::strong_ordering operator<=>(const T &, const T &) {
    return std::strong_ordering::less;
}
}
";
    let main = "#include \"dep/d.h\"
namespace legacy {
struct I { constexpr operator int() const { return 1; } };
struct ByValue { I m; bool operator==(const ByValue &) const = default; };
struct ByOrder { I m; std::strong_ordering operator<=>(const ByOrder &) const = default; };
struct B {};
struct R : B {};
constexpr bool operator==(const B &, const B &) { return true; }
struct ByBase { R m; bool operator==(const ByBase &) const = default; };
inline int by_value() { return ByValue() == ByValue() ? 1 : 7; }
inline int by_order() { return ByOrder() < ByOrder() ? 7 : 1; }
inline int by_base() { return ByBase() == ByBase() ? 1 : 7; }
}
int main() { return legacy::by_value() + legacy::by_order() + legacy::by_base(); }
";
    let extra = [("dep/d.h", dep)];
    let classes = ["struct ByValue", "struct ByOrder", "struct ByBase"];
    for standard in NEW {
        let engine = run("defaulted", standard, ENGINE, main, &extra, 3, (3, Some(3)));
        rejected(&engine, main, "DerivedChanged", &classes);
        let ladders = run("defaulted", standard, LADDERS, main, &extra, 3, (3, Some(3)));
        ladders.withheld(standard);
    }
}

/// KNOWN WRONG with GCC, not a wanted result: the engine publishes an image
/// that returns 14 with GCC instead of 2. A constexpr template and a generic
/// lambda with a written return type are used before the header of the
/// destination is read. After the move their second point of instantiation, at
/// the end of the unit, finds its hooks. Clang instantiates such a template at
/// its first use, and Slip reads what Clang does. GCC does it at the end. The
/// sources mean one thing at both points. The image does not, so it is
/// ill-formed, and no compiler has to say so ([temp.point]).
#[test]
fn known_wrong_gcc_finds_a_hook_that_is_read_after_the_first_use() {
    let dep = "#pragma once
namespace acme {
template <class T> constexpr int text(const T &) { return 7; }
template <class E> constexpr int operator|(E, E) { return 7; }
}
";
    let main = "namespace legacy {
struct B {};
struct R : B {};
enum E { a = 1, b = 1 };
constexpr int text(const B &) { return 1; }
}
template <class T> constexpr int named(T r) { return text(r); }
namespace legacy {
inline int lambda() { return [](auto x) -> int { return x | b; }(a); }
inline int call() { return named(R()); }
}
#include \"dep/d.h\"
int main() { return legacy::call() + legacy::lambda(); }
";
    for standard in ALL {
        let run = run("early", standard, ENGINE, main, &[("dep/d.h", dep)], 2, (2, Some(14)));
        moves(&run, 6, 0, standard);
    }
}

/// KNOWN WRONG with GCC, not a wanted result: the same in the standard
/// library. `std::swap` and the `swap` of the destination fit equally well at
/// the end of the unit, so GCC does not build the image.
#[test]
fn known_wrong_gcc_does_not_build_a_swap_that_is_read_after_the_first_use() {
    let dep = "#pragma once
namespace acme { template <class T> constexpr void swap(T &a, T &) { a.v = 7; } }
";
    let main = "#include <algorithm>
namespace legacy {
struct R { int v = 1; };
inline int reversed() { R r[2]; std::reverse(r, r + 2); return r[0].v; }
}
#include \"dep/d.h\"
int main() { return legacy::reversed(); }
";
    for standard in NEW {
        let run = run("reverse", standard, ENGINE, main, &[("dep/d.h", dep)], 1, (1, None));
        moves(&run, 2, 0, standard);
    }
}
