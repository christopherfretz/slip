//! WP-604 (`spec/landed/migrate/WP-604.md`). The judged control reads no
//! refusal of the plan. An opening whose stay the plan cannot honour takes the
//! ordinary loop's pins and is folded again, so both modes write the same
//! image. `migrate` links and runs each program before and after.
use super::wp571_split::{Run, migrate};
use super::*;

type Files<'a> = &'a [(&'a str, &'a str)];

/// Two overloads that move, and `$USE`, whose value is 2.
const MAIN: &str = r#"#include "s.h"
namespace legacy {
template <class T> int pick(T) { return 0; }
int pick(int) { return 0; }
}
template <class T> int call(T t) { return legacy::pick(t); }
int other();
int main() { return call(1) + ($USE - 2) + other(); }
"#;

/// `$FIRST` and two classes in one opening. The policy keeps `M`.
const OTHER: &str = r"#define PAIR(A, B) struct A { int n = 1; }; struct B { int n = 1; };
namespace legacy {
$FIRST
$PAIR
}
int other() { return legacy::M().n - legacy::N().n; }
";
const BY_MACRO: &str = "PAIR(M, N)";
const PLAIN: &str = "struct M { int n = 1; };\nstruct N { int n = 1; };";

const PARTIAL: &str = "#pragma once
namespace legacy {
template <class T> struct S { int v = 1; };
template <class T> struct S<const T> { int v = 2; };
}
";

/// The changed lines, without the file headers.
fn lines(run: &Run) -> Vec<&str> {
    let header = |l: &&str| l.starts_with("+++") || l.starts_with("---");
    run.patch.lines().filter(|l| l.starts_with(['+', '-']) && !header(l)).collect()
}

/// Both modes write the same lines and move `movers` entities.
fn both(tag: &str, main: &str, files: Files, policy: &str, movers: usize) -> [Run; 2] {
    let runs =
        [("ordinary", &[][..]), ("judged", &["--judged-control"][..])].map(|(mode, options)| {
            migrate(&format!("wp604-{tag}-{mode}"), main, files, policy, options, None)
        });
    for run in &runs {
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(run.side("movers").len(), movers, "{tag}: {:?}", run.summary);
    }
    let [ordinary, judged] = &runs;
    assert_eq!(lines(ordinary), lines(judged), "{tag}");
    assert_eq!(ordinary.side("movers"), judged.side("movers"), "{tag}");
    assert_eq!(ordinary.side("stayers"), judged.side("stayers"), "{tag}");
    runs
}

struct Shape {
    name: &'static str,
    header: &'static str,
    /// What the opening of the stay declares of the header's entity.
    first: &'static str,
    value: &'static str,
    extra: Files<'static>,
    movers: usize,
}

const SHAPES: &[Shape] = &[
    Shape {
        name: "partial-specialisation",
        header: PARTIAL,
        first: "template <class T> struct S;",
        value: "legacy::S<const int>().v",
        extra: &[],
        movers: 4,
    },
    Shape {
        name: "variable-template",
        header: "#pragma once
namespace legacy {
template <class T> inline int V = 1;
template <class T> inline int V<const T> = 2;
}
",
        first: "template <class T> extern int V;",
        value: "legacy::V<const int>",
        extra: &[],
        movers: 4,
    },
    Shape {
        name: "explicit-specialisation",
        header: "#pragma once
namespace legacy {
template <class T> struct S { int v = 1; };
template <> struct S<int> { int v = 2; };
}
",
        first: "template <class T> struct S;",
        value: "legacy::S<int>().v",
        extra: &[],
        movers: 4,
    },
    Shape {
        name: "member-definition",
        header: "#pragma once\nnamespace legacy {\nstruct S { int f(); };\n}\n",
        first: "struct S;",
        value: "legacy::S().f()",
        extra: &[("s.cpp", "#include \"s.h\"\nnamespace legacy { int S::f() { return 2; } }\n")],
        movers: 3,
    },
    Shape {
        name: "enum",
        header: "#pragma once\nnamespace legacy {\nenum class E : int { A = 2 };\n}\n",
        first: "enum class E : int;",
        value: "int(legacy::E::A)",
        extra: &[],
        movers: 3,
    },
    Shape {
        name: "function",
        header: "#pragma once\nnamespace legacy {\nint f();\n}\n",
        first: "int f();",
        value: "legacy::f()",
        extra: &[("s.cpp", "#include \"s.h\"\nnamespace legacy { int f() { return 2; } }\n")],
        movers: 3,
    },
];

/// The entity declared beside the stay moves in every file, or the image does
/// not link. A macro writes `M` and `N` together, so `N` stays with `M`.
#[test]
fn wp604_a_stay_written_by_a_macro_keeps_its_neighbour_in_both_modes() {
    for s in SHAPES {
        let main = MAIN.replace("$USE", s.value);
        let other = OTHER.replace("$FIRST", s.first).replace("$PAIR", BY_MACRO);
        let mut files = vec![("s.h", s.header), ("other.cpp", &*other)];
        files.extend(s.extra);
        let [_, judged] = both(s.name, &main, &files, "stay legacy::M", s.movers);
        assert_eq!(judged.side("stayers").len(), 2, "{}: {:?}", s.name, judged.summary);
        assert_eq!(get_u64(&judged.summary, "pins_added"), Some(1), "{}", s.name);
    }
}

/// A stay written by itself is honoured by the first fold, and nothing is pinned.
#[test]
fn wp604_a_plainly_written_stay_pins_nothing() {
    for s in SHAPES {
        let main = MAIN.replace("$USE", s.value);
        let other = OTHER.replace("$FIRST", s.first).replace("$PAIR", PLAIN);
        let mut files = vec![("s.h", s.header), ("other.cpp", &*other)];
        files.extend(s.extra);
        let tag = format!("{}-plain", s.name);
        let run = migrate(
            &format!("wp604-{tag}"),
            &main,
            &files,
            "stay legacy::M",
            &["--judged-control"],
            None,
        );
        assert_eq!(get_u64(&run.summary, "pins_added"), Some(0), "{tag}");
        assert!(!run.side("stayers").is_empty(), "{tag}: {:?}", run.summary);
    }
}

const CHAIN: Files = &[
    ("s.h", PARTIAL),
    (
        "third.cpp",
        "#define DECL(A, B) struct A; struct B;
namespace legacy {
DECL(N, Q)
struct Free { int k; };
}
int third() { return legacy::Free{0}.k; }
",
    ),
    (
        "fourth.cpp",
        "#define DECL(A, B) struct A; struct B;
namespace legacy {
DECL(Q, R)
struct Free4 { int k; };
}
int fourth() { return legacy::Free4{0}.k; }
",
    ),
    (
        "q.cpp",
        "namespace legacy { struct Q { int q = 0; }; struct R { int q = 0; }; }
int q() { return legacy::Q().q + legacy::R().q; }
",
    ),
];

/// `M` holds `N`, `N` holds `Q` and `Q` holds `R`, each in another file. Only
/// the fold that has one pin shows the next, and the order of the files does
/// not matter.
#[test]
fn wp604_each_fold_can_show_the_next_pin_in_any_order_of_the_files() {
    let other = OTHER.replace("$FIRST", "template <class T> struct S;").replace("$PAIR", BY_MACRO);
    let main = MAIN.replace("$USE", "legacy::S<const int>().v");
    let mut files = CHAIN.to_vec();
    files.push(("other.cpp", &other));
    let [_, judged] = both("chain", &main, &files, "stay legacy::M", 6);
    assert_eq!(get_u64(&judged.summary, "pins_added"), Some(3), "{:?}", judged.summary);
    assert_eq!(get_field(&judged.summary, "rounds").unwrap().as_array().unwrap().len(), 1);
    files.reverse();
    let [_, reversed] = both("chain-reversed", &main, &files, "stay legacy::M", 6);
    let sorted = |run: &Run| {
        let mut lines: Vec<_> = lines(run).into_iter().map(str::to_owned).collect();
        lines.sort();
        lines
    };
    assert_eq!(sorted(&judged), sorted(&reversed));
}

/// Without the pins these images would compile and not link: the declaration
/// beside the stay would keep the old namespace, and its definition would not.
#[test]
fn wp604_a_declaration_and_its_definition_stay_together_across_files() {
    let cases: [(&str, &str, &str, &str); 3] = [
        (
            "class",
            "#define DECL(A, B) struct A; struct B;
namespace legacy { DECL(M, N) }
int take(legacy::N *);
int main() { return take(nullptr); }
",
            "#define DEF(A, B) struct A { int n = 1; }; struct B { int n = 1; };
namespace legacy { DEF(N, R) }
int take(legacy::N *) { return 0; }
int b() { return legacy::R().n; }
",
            "stay legacy::M",
        ),
        (
            "function",
            "#define DECL(A, B) int A(); int B();
namespace legacy { DECL(M, N) }
int main() { return legacy::N(); }
",
            "namespace legacy { int N() { return 0; } }\n",
            "stay legacy::M",
        ),
        (
            "variable",
            "namespace legacy { extern int x, y; }
int main() { return legacy::y; }
",
            "namespace legacy { int y; }\n",
            "stay legacy::x",
        ),
    ];
    for (name, main, b, policy) in cases {
        let tag = format!("wp604-across-{name}");
        let run = migrate(&tag, main, &[("b.cpp", b)], policy, &["--judged-control"], None);
        assert!(run.side("movers").is_empty(), "{tag}: {:?}", run.summary);
        assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
        assert_eq!(run.stop(), "base_verified", "{tag}: {:?}", run.summary);
    }
}

/// A limit, and not one of the pins: `Q` cannot move, because the destination
/// has one. The judged control finds no step for that error and publishes
/// nothing, with or without a stay. The ordinary loop holds the reader back.
#[test]
fn wp604_a_collision_at_the_destination_is_not_cured_by_the_pins_of_a_stay() {
    let header = format!("{PARTIAL}namespace acme {{ struct Q {{ int n = 0; }}; }}\n");
    let main = MAIN.replace("$USE", "legacy::S<const int>().v");
    let q = "struct Q { int n = 0; };";
    let end = "int other() { return 0; }\n";
    let cases = [
        (
            "macro",
            format!(
                "#define PAIR(A, B) struct A; struct B;\n#include \"s.h\"\nnamespace legacy {{\nPAIR(M, N)\n{q}\n}}\n{end}"
            ),
            "stay legacy::M",
        ),
        ("no-stay", format!("#include \"s.h\"\nnamespace legacy {{\n{q}\n}}\n{end}"), ""),
    ];
    for (name, other, policy) in cases {
        let files = [("s.h", &*header), ("other.cpp", &*other)];
        let run = |mode: &str, options| {
            migrate(&format!("wp604-collision-{name}-{mode}"), &main, &files, policy, options, None)
        };
        let judged = run("judged", &["--judged-control"]);
        assert_eq!(judged.stop(), "rejected", "{name}: {:?}", judged.summary);
        assert!(judged.patch.is_empty() && judged.side("movers").is_empty(), "{name}");
        let ordinary = run("ordinary", &[]);
        assert_eq!(ordinary.stop(), "refusal_free", "{name}: {:?}", ordinary.summary);
        assert_eq!(ordinary.side("movers").len(), 2, "{name}: {:?}", ordinary.summary);
    }
}
