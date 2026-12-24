//! WP-755. A declaration in an opening that a read-only macro writes stays,
//! and its text may still find a neighbour that moves. The judge refutes that
//! lookup, and the record of the lookup says what it found: that unit stays as
//! well. Each step takes one image, so two limits end the steps, and the rest
//! is held with its whole file.
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::{control, same_value, stays};
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
/// The limits speak of this budget. The other tests of the control have 5.
const ROUNDS: &str = "40";
/// The chains run at one standard. What counts a step and what ends the steps
/// does not depend on it: at C++17, C++20 and C++23 each of these chains took
/// the same steps and images and published the same files.
const CHAINS: &str = "c++23";
const OPENINGS: &str = "#pragma once\n#define NS_OPEN namespace legacy {\n#define NS_CLOSE }\n";
const RIVAL: &str = "template <class T> int helper(T) { return 80; }\n";
const FOREIGN: &str =
    "namespace dep { struct B {}; template <class T> int helper(const T&) { return 70; } }\n";
const LIBRARY: &str = "#include <vector>
namespace dep { struct D { int d = 4; }; inline int helper(const D& x) { return x.d; } }\n";
const K: &str = "template <class T> struct K { int f(T t) { return helper(t); } };\n";
const FAR: &str = "namespace legacy { struct Far { int n = 4; }; }
int other() { return legacy::Far{}.n; }\n";

fn judged(standard: &str, tag: &str, main: &str, extra: &[(&str, &str)], value: i32) -> Run {
    let tag = format!("kept-lookup-{tag}-{standard}");
    let flag = format!("-std={standard}");
    let run = migrate_limited(ROUNDS, &[&flag], &tag, main, extra, "", &["--judged-control"]);
    // The sources and the image, built with Clang and with GCC 13 and 14.
    same_value(standard, &run.root, &run.summary, value);
    run
}

/// THE INVARIANT of the rule. It may use rounds, but never the last ones: a run
/// that had another end `before` the rule does not end for want of a round,
/// and one that published still does.
fn keeps_its_end(before: &str, run: &Run, tag: &str) {
    assert_ne!(before, "budget_exhausted", "{tag}");
    assert_ne!(run.stop(), "budget_exhausted", "{tag}: {:?}", run.summary);
    if before == "refusal_free" {
        assert_eq!(run.stop(), before, "{tag}: {:?}", run.summary);
    }
}

/// The steps, the files at their own limit, and those that the share of the
/// whole run stopped.
fn counted(run: &Run) -> [u64; 3] {
    let counts = control(&run.summary).get("kept_lookups").unwrap();
    ["steps", "files_at_limit", "files_at_run_limit"].map(|key| get_u64(counts, key).unwrap())
}

fn moves(run: &Run, file: &str) -> bool {
    run.patch.lines().any(|l| l.starts_with("+++ ") && l.ends_with(file))
}

/// `n` functions, each calls the next. The last one has a value or calls what
/// stays in the next file.
fn calls(i: usize, n: usize, end: &str) -> String {
    let body = |j| if j < n { format!("a{i}_{}(t)", j + 1) } else { end.into() };
    let line = |j| format!("template <class T> int a{i}_{j}(T t) {{ return {}; }}\n", body(j));
    let chain: String = (1..=n).rev().map(line).collect();
    format!(
        "namespace legacy {{\n{chain}}}\nNS_OPEN
template <class T> struct K{i} {{ int f(T t) {{ return a{i}_1(t); }} }};\nNS_CLOSE\n"
    )
}

const VALUE: &str = "int(sizeof(t)) + 1";

/// One chain through `files` headers with `n` steps in each, and a file that
/// has nothing to do with it. That file was published before the rule.
fn chain(standard: &str, files: usize, n: usize) -> Run {
    let header = |i| {
        let (include, end) = if i == files {
            (String::new(), VALUE.into())
        } else {
            (format!("#include \"h{}.h\"\n", i + 1), format!("K{}<T>{{}}.f(t)", i + 1))
        };
        let text = calls(i, n, &end);
        (format!("h{i}.h"), format!("#pragma once\n#include \"dep/d.h\"\n{include}{text}"))
    };
    let headers: Vec<_> = (1..=files).map(header).collect();
    let mut extra: Vec<_> = headers.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    extra.extend([("dep/d.h", OPENINGS), ("b.cpp", FAR)]);
    let main = "#include \"h1.h\"\nint other();\nnamespace legacy { struct V { int v = 1; }; }
int main() { legacy::V v; return legacy::K1<int>{}.f(3) + v.v + other(); }\n";
    let run = judged(standard, &format!("{files}x{n}"), main, &extra, 10);
    keeps_its_end("refusal_free", &run, &format!("{standard} {files}x{n}"));
    assert!(moves(&run, "b.cpp"), "{standard} {files}x{n}: {}", run.patch);
    run
}

/// Ten steps in one file: all are made, and the file moves as well. With one
/// more the file is held whole after ten, and a chain far longer than the
/// budget costs no more than that.
#[test]
fn wp755_the_steps_in_one_file_end_at_ten() {
    for (n, counts, main) in
        [(10, [10, 0, 0], true), (11, [10, 1, 0], false), (45, [10, 1, 0], false)]
    {
        let run = chain(CHAINS, 1, n);
        assert_eq!(counted(&run), counts, "{CHAINS} {n}");
        assert_eq!(moves(&run, "m.cpp"), main, "{CHAINS} {n}: {}", run.patch);
    }
}

/// No file is at its limit here, and one step a file would use up the budget.
/// The steps end for all files when half of the rounds are used.
#[test]
fn wp755_the_steps_through_files_end_at_half_of_the_rounds() {
    for (files, n) in [(5, 9), (9, 5), (20, 2), (45, 1)] {
        let run = chain(CHAINS, files, n);
        assert_eq!(counted(&run), [19, 0, 1], "{CHAINS} {files}x{n}");
        assert!(!moves(&run, "m.cpp"), "{CHAINS} {files}x{n}: {}", run.patch);
    }
    let run = chain(CHAINS, 2, 9);
    assert_eq!(counted(&run), [18, 0, 0], "{CHAINS}");
    assert!(moves(&run, "m.cpp"), "{CHAINS}: {}", run.patch);
}

/// Files that fail at the same time share the images: 9 steps in each of five.
/// With 12 each file comes to its own limit.
#[test]
fn wp755_files_that_fail_together_step_together() {
    for (n, counts) in [(9, [45, 0, 0]), (12, [50, 5, 0])] {
        let file = |i| {
            let text = calls(i, n, VALUE);
            let call = format!("int g{i}() {{ return legacy::K{i}<int>{{}}.f(3); }}\n");
            (format!("f{i}.cpp"), format!("#include \"dep/d.h\"\n{text}{call}"))
        };
        let files: Vec<_> = (1..=5).map(file).collect();
        let mut extra: Vec<_> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        extra.extend([("dep/d.h", OPENINGS), ("b.cpp", FAR)]);
        let main = "int g1(); int g2(); int g3(); int g4(); int g5(); int other();
int main() { return g1() + g2() + g3() + g4() + g5() + other(); }\n";
        let run = judged(CHAINS, &format!("together-{n}"), main, &extra, 29);
        keeps_its_end("refusal_free", &run, &format!("{CHAINS} {n}"));
        assert_eq!(counted(&run), counts, "{CHAINS} {n}");
        assert!(moves(&run, "b.cpp"), "{CHAINS} {n}: {}", run.patch);
    }
}

struct Program {
    name: &'static str,
    /// Before the macros of the read-only header.
    dep: &'static str,
    /// Around `NS_OPEN` and `NS_CLOSE`: before, inside and after them.
    text: [&'static str; 3],
    main: &'static str,
    value: i32,
    /// How the run ended before the rule. At C++20 and C++23 the two of a
    /// library were `rejected`, as they are now.
    before: &'static str,
    /// What the rule keeps.
    kept: &'static [&'static str],
}

const TEMPLATE: &str = "namespace legacy {
template <class T> int helper(T t) { return int(sizeof(t)) + 1; }
struct V { int v = 1; };\n}\n";
const CLASS: &str = "namespace legacy {
struct X { int n = 6; };\ninline int helper(const X& x) { return x.n; }
struct V { int v = 1; };\n}\n";
const DERIVED: &str = "namespace legacy {
struct D : dep::B { int n = 6; };\ninline int helper(const D& x) { return x.n; }
struct V { int v = 1; };\n}\n";
const CALLER: &str = "namespace legacy {
inline int helper(long i) { return 40; }\nstruct U { int g() { return helper(5); } };\n}\n";
const ONLY_CALLER: &str = "namespace legacy {\nstruct U { int g() { return helper(5); } };\n}\n";
const PROBE: &str = "namespace legacy {
template <class T> auto probe(T t, int) -> decltype(helper(t)) { return 3; }
template <class T> int probe(T, long) { return 90; }
struct U { int g() { return probe(5, 0); } };\n}\n";
const OF_INT: &str = "legacy::K<int>{}.f(3)";
const OF_X: &str = "legacy::K<legacy::X>{}.f(legacy::X{})";
const OF_D: &str = "legacy::K<legacy::D>{}.f(legacy::D{})";
const LOST: &str = "base_verified";
const HELPER: &[&str] = &["legacy::helper"];
const OF_X_KEPT: &[&str] = &["legacy::helper(const legacy::X &)"];
const OF_D_KEPT: &[&str] = &["legacy::helper(const legacy::D &)"];

const fn program(
    name: &'static str,
    dep: &'static str,
    text: [&'static str; 3],
    main: &'static str,
    value: i32,
    kept: &'static [&'static str],
) -> Program {
    Program { name, dep, text, main, value, before: LOST, kept }
}

const PROGRAMS: [Program; 21] = [
    // Lost before: the unit that is kept calls one that moved.
    program("template", "", [TEMPLATE, K, ""], OF_INT, 6, HELPER),
    program("not-instantiated", "", [TEMPLATE, K, ""], "int(sizeof(legacy::K<int>))", 2, HELPER),
    program("own-class", "", [CLASS, K, ""], OF_X, 7, OF_X_KEPT),
    program(
        "other-overload",
        "",
        [
            CLASS,
            "inline int helper(int i) { return i + 1; }
template <class T> struct K { int f(T t) { return helper(t); } };\n",
            "",
        ],
        OF_INT,
        5,
        OF_X_KEPT,
    ),
    program(
        "directive-inside",
        "",
        [
            TEMPLATE,
            "using namespace legacy;
template <class T> struct K { int f(T t) { return helper(t); } };\n",
            "",
        ],
        OF_INT,
        6,
        HELPER,
    ),
    // A caller that moves must not select another function than before.
    program(
        "overload",
        "",
        [TEMPLATE, K, CALLER],
        "legacy::K<int>{}.f(3) + legacy::U{}.g()",
        11,
        HELPER,
    ),
    program(
        "overload-not-instantiated",
        "",
        [TEMPLATE, K, CALLER],
        "int(sizeof(legacy::K<int>)) + legacy::U{}.g()",
        7,
        HELPER,
    ),
    program(
        "outer-rival",
        RIVAL,
        [TEMPLATE, K, ONLY_CALLER],
        "legacy::K<int>{}.f(3) + legacy::U{}.g()",
        11,
        HELPER,
    ),
    program(
        "rival-of-a-base",
        FOREIGN,
        [DERIVED, K, "namespace legacy {\nstruct U { int g() { return helper(D{}); } };\n}\n"],
        "legacy::K<legacy::D>{}.f(legacy::D{}) + legacy::U{}.g()",
        13,
        OF_D_KEPT,
    ),
    program(
        "rival-of-a-base-in-a-template",
        FOREIGN,
        [
            DERIVED,
            K,
            "namespace legacy {\ntemplate <class T> struct U { int g(T t) { return helper(t); } };\n}\n",
        ],
        "legacy::K<legacy::D>{}.f(legacy::D{}) + legacy::U<legacy::D>{}.g(legacy::D{})",
        13,
        OF_D_KEPT,
    ),
    program(
        "using-declaration",
        "",
        [
            TEMPLATE,
            K,
            "namespace legacy {\ninline int helper(long i) { return 40; }\n}
namespace user { using legacy::helper; inline int g() { return helper(5); } }\n",
        ],
        "legacy::K<int>{}.f(3) + user::g()",
        11,
        HELPER,
    ),
    program(
        "probe",
        "",
        [TEMPLATE, K, PROBE],
        "legacy::K<int>{}.f(3) + legacy::U{}.g()",
        9,
        HELPER,
    ),
    program(
        "probe-own-class",
        "",
        [
            CLASS,
            K,
            "namespace legacy {
template <class T> auto probe(T t, int) -> decltype(helper(t)) { return 3; }
template <class T> int probe(T, long) { return 90; }
struct U { int g() { return probe(X{}, 0); } };\n}\n",
        ],
        "legacy::K<legacy::X>{}.f(legacy::X{}) + legacy::U{}.g()",
        10,
        OF_X_KEPT,
    ),
    program(
        "chosen-later",
        "",
        [
            "namespace legacy {\nstruct X { int n = 6; };
template <class T> int helper(const T&) { return 90; }\nstruct V { int v = 1; };\n}\n",
            K,
            "namespace legacy {\ninline int helper(const X& x) { return x.n; }\n}\n",
        ],
        OF_X,
        7,
        HELPER,
    ),
    program(
        "two-found",
        "",
        [
            "namespace legacy {\ntemplate <class T> int helper(T t) { return int(sizeof(t)) + 1; }
inline int helper(int i) { return i + 7; }\nstruct V { int v = 1; };\n}\n",
            K,
            ONLY_CALLER,
        ],
        "legacy::K<int>{}.f(3) + legacy::U{}.g()",
        23,
        &["legacy::helper", "legacy::helper(int)"],
    ),
    program("by-its-class", FOREIGN, [DERIVED, K, ""], OF_D, 7, OF_D_KEPT),
    // Published before the rule too, and the rule has nothing to do.
    Program {
        before: "refusal_free",
        ..program(
            "using-inside",
            "",
            [
                "namespace legacy { namespace d {
template <class T> int helper(T t) { return int(sizeof(t)) + 1; }\n}\nstruct V { int v = 1; }; }\n",
                "using d::helper;
template <class T> struct K { int f(T t) { return helper(t); } };\n",
                "",
            ],
            OF_INT,
            6,
            &[],
        )
    },
    Program {
        before: "refusal_free",
        ..program(
            "using-outside",
            "",
            [
                "namespace legacy {
template <class T> int helper(T t) { return int(sizeof(t)) + 1; }\nstruct V { int v = 1; };\n}
using legacy::helper;\n",
                K,
                "",
            ],
            OF_INT,
            6,
            &[],
        )
    },
    // The judge keeps the caller, which would move. Then the rule keeps what it finds.
    program(
        "caller-kept-by-the-judge",
        "",
        [
            "",
            "inline int helper(int i) { return i + 1; }\n",
            "namespace legacy {\ninline int helper(long i) { return 40; }
template <class T> struct K { int f(T t) { return helper(t); } };\nstruct V { int v = 1; };\n}\n",
        ],
        OF_INT,
        5,
        &["legacy::helper(long)"],
    ),
    // Verify cannot decide rows in the library's own headers from C++20 on.
    program("library", LIBRARY, [CLASS, K, ""], "legacy::K<dep::D>{}.f(dep::D{})", 5, OF_X_KEPT),
    program(
        "library-vector",
        "#include <vector>\n",
        [
            "namespace legacy {
template <class T> int helper(const std::vector<T>& v) { return int(v.size()) + 5; }
struct V { int v = 1; };\n}\n",
            K,
            "",
        ],
        "legacy::K<std::vector<int>>{}.f({})",
        6,
        HELPER,
    ),
];

fn migrated(standard: &str, p: &Program) -> Run {
    let dep = format!("{}{OPENINGS}", p.dep);
    let [before, inside, after] = p.text;
    let main = format!(
        "#include \"dep/d.h\"\n{before}NS_OPEN\n{inside}NS_CLOSE\n{after}
int main() {{ legacy::V v; return {} + v.v; }}\n",
        p.main
    );
    judged(standard, p.name, &main, &[("dep/d.h", &dep)], p.value)
}

/// What the judge found refuted keeps what it names, and what still moves
/// selects the same functions as before.
#[test]
fn wp755_what_a_kept_text_finds_stays() {
    for standard in STANDARDS {
        for p in &PROGRAMS {
            let run = migrated(standard, p);
            keeps_its_end(p.before, &run, &format!("{standard} {}", p.name));
            let decided = !p.name.starts_with("library") || standard == "c++17";
            let stop = if decided { "refusal_free" } else { "rejected" };
            assert_eq!(run.stop(), stop, "{standard} {}: {:?}", p.name, run.summary);
            let mut kept: Vec<_> = stays(&run.summary)
                .into_iter()
                .filter(|(_, why, _)| *why == "kept_lookup")
                .flat_map(|(units, ..)| units.into_iter().map(str::to_owned).collect::<Vec<_>>())
                .collect();
            kept.sort_unstable();
            assert_eq!(kept, p.kept, "{standard} {}", p.name);
        }
    }
}
