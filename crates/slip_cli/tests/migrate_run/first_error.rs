//! WP-749. A compiler error rejects an image and names no unit that moves.
//! What is around the reader's first error stays: at its own place, else at
//! that of the instantiation, else at the macro invocation that wrote it.
//!
//! Each program is built with Clang 19, GCC 13 and GCC 14 before the run and
//! from the image, and returns the same value.
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::{causes, same_value};

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const ENGINE: &[&str] = &["--judged-control", "--closed-world", "--placement-assumptions"];
const LADDERS: &[&str] = &["--site-ladders", "--closed-world", "--placement-assumptions"];
const ORDINARY: &[&str] = &["--closed-world", "--placement-assumptions"];

const DEP: &str = "#pragma once
#define THING Thing
#define CALL() Thing
#define LIST(X) X(Node) X(Leaf)
namespace legacy {
template <class T> struct Box { T *p; };
struct Thing { int n = 1; };
template <class T> int use(T t) { return t.n; }
class Ctx;
inline int take(Ctx &) { return 0; }
}
";

struct Program<'a> {
    name: &'a str,
    /// What the read-only header has beside [`DEP`].
    dep: &'a str,
    header: &'a str,
    main: &'a str,
    value: i32,
    /// What stays in the engine, step by step.
    stays: &'a [&'a str],
    /// The units that move in the engine and with the ladders.
    moved: [usize; 2],
}

impl Program<'_> {
    fn run(&self, standard: &str, mode: &str, options: &[&str]) -> Run {
        let tag = format!("first-error-{}-{mode}-{standard}", self.name);
        let dep = format!("{DEP}{}", self.dep);
        let header = format!("#pragma once\n#include \"dep/dep.h\"\n{}", self.header);
        let main = format!("#include \"h.h\"\n{}", self.main);
        let files = [("dep/dep.h", &*dep), ("h.h", &*header), ("table.def", TABLE_FILE)];
        let flags = [&*format!("-std={standard}")];
        let run = migrate_limited("40", &flags, &tag, &main, &files, "", options);
        same_value(standard, &run.root, &run.summary, self.value);
        run
    }

    fn check(&self) {
        for standard in STANDARDS {
            let name = format!("{} {standard}", self.name);
            let engine = self.run(standard, "engine", ENGINE);
            assert_eq!(causes(&engine.root, &engine.summary), self.stays, "{name}");
            let ladders = self.run(standard, "ladders", LADDERS);
            let moved = [&engine, &ladders].map(|run| run.side("movers").len());
            assert_eq!(moved, self.moved, "{name}: {:?}", engine.summary);
        }
        // Here the value is what counts.
        self.run("c++23", "ordinary", ORDINARY);
    }
}

/// `THING` has no `)`, so nothing delimits its invocation, which still has a
/// place. The users of `T` have errors of their own and move all the same.
#[test]
fn the_unit_around_a_macro_without_arguments_stays() {
    let header = "namespace legacy { using T = THING; inline int apart() { return 8; } }\n";
    let main = "namespace legacy { int f(T t) { return t.n; } int g(T t) { return t.n + 1; } }
int main() { return legacy::f({}) + legacy::g({}) + legacy::apart(); }\n";
    let stays = &["diagnostic: legacy::T"];
    let program =
        Program { name: "object", dep: "", header, main, value: 11, stays, moved: [3, 3] };
    program.check();
}

/// The error is in a function template of the read-only header: `use` gets the
/// `Thing` of the destination, which has no `n`. Its instantiation is in `f`.
#[test]
fn the_unit_around_the_instantiation_stays() {
    let dep = "namespace acme { struct Thing { int other = 9; }; }\n";
    let header = "namespace legacy {
inline int f() { return use(THING()); }
inline int apart() { return 8; }
}\n";
    let main = "int main() { return legacy::f() + legacy::apart(); }\n";
    let stays = &["diagnostic: legacy::f()"];
    Program { name: "frame", dep, header, main, value: 9, stays, moved: [1, 1] }.check();
}

/// The destination has a `Thing` of its own, which `THING` would name without
/// an error: `f` would return 9. A finding rejects that image, no error does.
#[test]
fn a_macro_that_would_name_another_class_is_not_written() {
    let dep = "namespace acme { struct Thing { int n = 9; }; }\n";
    let header = "namespace legacy { using T = THING; inline int apart() { return 8; } }\n";
    let main = "namespace legacy { int f(T t) { return t.n; } }
int main() { return legacy::f({}) + legacy::apart(); }\n";
    let stays = &["finding: legacy::T; finding: legacy::f(legacy::Thing)"];
    Program { name: "silent", dep, header, main, value: 9, stays, moved: [1, 1] }.check();
}

const TABLE_FILE: &str = "#ifndef ROW
#define ROW(C)
#endif
ROW(Node)
ROW(Leaf)
#undef ROW
";

/// Where a list of classes is written: as a macro in the project's header or
/// in the read-only one, or in a file that is included once for each use.
#[derive(Clone, Copy)]
enum List {
    Own,
    ReadOnly,
    File,
}

impl List {
    /// `row` for each class.
    fn each(self, row: &str) -> String {
        let expand = match self {
            Self::Own => "TABLE(ROW)\n#undef ROW\n",
            Self::ReadOnly => "LIST(ROW)\n#undef ROW\n",
            Self::File => "#include \"table.def\"\n",
        };
        format!("#define ROW(C) {row}\n{expand}")
    }

    /// Classes of a list that stay, because `Ctx` is declared read-only and
    /// `Impl` is a friend of all. `before`, what `row` gives and `rest` could
    /// move, but the names in `row` cannot be written for one class only.
    fn header(self, before: &str, row: &str, rest: &str) -> String {
        let [ahead, rows] = ["class C;", row].map(|row| self.each(row));
        format!(
            "#define TABLE(X) X(Node) X(Leaf)
namespace legacy {{
{ahead}class Impl;
class Node {{ friend class Impl; public: int n = 1; }};
class Leaf {{ friend class Impl; public: int n = 2; }};
class Ctx {{ friend class Impl; int s = 0; public: int f(Node &n) {{ return n.n; }} }};
class Impl {{ public: int g(Ctx &c) {{ return c.s; }} }};
}}
namespace legacy {{
{before}{rows}{rest}inline int apart() {{ return 8; }}
}}
"
        )
    }
}

const ALIAS: &str = "using Temp##C = Box<C>;";
const COUNT: &str = "inline int count(TempNode a, TempLeaf b) { return a.p->n * 10 + b.p->n; }\n";

/// `main` returns the sum of `first`, `n` and `l` having the two classes, and
/// of the 8 of `apart`.
fn sum(first: &str) -> String {
    format!(
        "int main() {{ legacy::Node n; legacy::Leaf l; (void)n; (void)l;
return {first} + legacy::apart(); }}\n"
    )
}

const ALIASES: &str = "diagnostic: legacy::TempLeaf; diagnostic: legacy::TempNode";
const COUNTED: &str = "legacy::count({&n}, {&l})";

/// The first error is in the list, where no unit is. The invocation of the
/// list is around all that its rows declare.
#[test]
fn what_a_list_of_classes_declares_stays() {
    let info = "template <class T> struct Info { static constexpr int v = 0; };\n";
    let specialize = "template <> struct Info<C> { static constexpr int v = sizeof(C) + 1; };";
    let visit = "inline int visit##C(C &c) { return c.n; }";
    let more = "inline int more(Node &n) { return visitNode(n); }\n";
    let with_info = "legacy::Info<legacy::Node>::v";
    for (name, before, row, rest, first, value, stays, moved) in [
        ("alias", "", ALIAS, COUNT, COUNTED, 20, ["TempLeaf", "TempNode"], 2),
        (
            "info",
            info,
            specialize,
            "",
            with_info,
            13,
            ["Info<legacy::Leaf>", "Info<legacy::Node>"],
            1,
        ),
        (
            "function",
            "",
            visit,
            more,
            "legacy::more(n)",
            9,
            ["visitLeaf(legacy::Leaf &)", "visitNode(legacy::Node &)"],
            2,
        ),
    ] {
        let header = List::Own.header(before, row, rest);
        let stays = stays.map(|unit| format!("diagnostic: legacy::{unit}")).join("; ");
        let (main, stays, moved) = (sum(first), &[&*stays], [moved; 2]);
        Program { name, dep: "", header: &header, main: &main, value, stays, moved }.check();
    }
}

/// WAITS FOR WP-756. The same classes in a file that is included for each use.
/// The error is in that file, where no unit is and no macro was invoked. What
/// has the next errors stays, and in the end all that the reader reads. The
/// directive is around the declarations that have to stay.
#[test]
fn waits_for_wp756_a_list_in_a_file_holds_back_all() {
    let header = List::File.header("", ALIAS, COUNT);
    let main = sum(COUNTED);
    let stays = &[
        "diagnostic: legacy::count(legacy::Box<legacy::Node>, legacy::Box<legacy::Leaf>)",
        "diagnostic: use of undeclared identifier 'Node': all that m.cpp reads: \
         legacy::TempLeaf; legacy::TempNode; legacy::apart()",
    ];
    let program = Program {
        name: "file",
        dep: "",
        header: &header,
        main: &main,
        value: 20,
        stays,
        moved: [0, 2],
    };
    program.check();
}

const PICK: &str = "diagnostic: legacy::pick(legacy::Kind)";

/// Lists that must not be written for one of their uses: a value of the image
/// would change, or a name would find another class. Each is judged, and no
/// image is published in which it does.
#[test]
fn a_list_with_another_use_is_never_written_wrong() {
    let read_only = "namespace legacy {
#define ROW(C) class C; inline int of##C(C *p) { return p ? 1 : 2; }
LIST(ROW)
#undef ROW
}\n";
    let same = "namespace acme { struct Node { int n = 6; }; struct Leaf { int n = 7; }; }\n";
    let one = "namespace acme { struct Node { int n = 6; }; }\n";
    let own = |row: &str| List::Own.header("", ALIAS, &format!("{COUNT}{}", List::Own.each(row)));
    // The length of the name is in the value.
    let string = own("inline int size##C(Box<C> b) { return sizeof(#C) + b.p->n; }");
    // `id##C` is one token, and no candidate can write a path in front of it.
    let ids = "inline int idNode() { return 3; }\ninline int idLeaf() { return 4; }\n";
    let paste = List::Own.header(
        ids,
        ALIAS,
        &format!(
            "{COUNT}{}",
            List::Own.each("inline int call##C(Box<C> b) { return id##C() + b.p->n; }")
        ),
    );
    // The enumerators and the cases of a `switch` are the rows of the list.
    let switch = |case: &str| {
        let [kinds, cases] = ["K##C,", case].map(|row| List::Own.each(row));
        let rest = format!(
            "{COUNT}enum Kind {{\n{kinds}KEnd }};
inline int pick(Kind k) {{ switch (k) {{\n{cases}default: return 0; }} }}\n"
        );
        List::Own.header("", ALIAS, &rest)
    };
    let [pasted, scoped] =
        ["case K##C: return 30 + C().n;", "case Kind::K##C: return 30 + C().n;"].map(switch);
    // The list is in the old and in the new namespace.
    let both = format!(
        "{}namespace acme {{\n{}}}\n",
        List::Own.header("", ALIAS, COUNT),
        List::Own.each("struct C { int n = 5; };")
    );
    let plain = List::Own.header("", ALIAS, COUNT);
    let from_dep = List::ReadOnly.header("", ALIAS, COUNT);
    let sizes = "diagnostic: legacy::sizeLeaf(legacy::Box<legacy::Leaf>); \
                 diagnostic: legacy::sizeNode(legacy::Box<legacy::Node>)";
    let calls = "diagnostic: legacy::callLeaf(legacy::Box<legacy::Leaf>); \
                 diagnostic: legacy::callNode(legacy::Box<legacy::Node>)";
    let ids_left = "diagnostic: use of undeclared identifier 'idNode': all that m.cpp reads: \
                    legacy::apart(); \
                    legacy::count(legacy::Box<legacy::Node>, legacy::Box<legacy::Leaf>); \
                    legacy::idLeaf(); legacy::idNode()";
    let taken = "diagnostic: no matching function for call to 'count': all that m.cpp reads: \
                 legacy::TempLeaf; legacy::TempNode; legacy::apart(); \
                 legacy::count(legacy::Box<legacy::Node>, legacy::Box<legacy::Leaf>)";
    let kinds_left = "diagnostic: use of undeclared identifier 'KNode': all that m.cpp reads: \
                      legacy::Kind; legacy::apart(); \
                      legacy::count(legacy::Box<legacy::Node>, legacy::Box<legacy::Leaf>)";
    for (name, dep, header, first, value, stays, moved) in [
        ("read-only", read_only, &from_dep, "", 20, &[ALIASES][..], [2, 2]),
        ("both", "", &both, "acme::Node().n + ", 25, &[ALIASES], [2, 2]),
        ("string", "", &string, "legacy::sizeNode({&n}) + ", 26, &[ALIASES, sizes], [2, 2]),
        ("paste", "", &paste, "legacy::callNode({&n}) + ", 24, &[ALIASES, calls, ids_left], [0, 0]),
        (
            "switch",
            "",
            &pasted,
            "legacy::pick(legacy::KLeaf) + ",
            52,
            &[ALIASES, PICK, kinds_left],
            [0, 0],
        ),
        (
            "switch-scoped",
            "",
            &scoped,
            "legacy::pick(legacy::KLeaf) + ",
            52,
            &[ALIASES, PICK],
            [3, 3],
        ),
        ("taken", same, &plain, "", 20, &[taken], [0, 0]),
        ("taken-one", one, &plain, "", 20, &[ALIASES], [2, 0]),
    ] {
        let main = sum(&format!("{first}{COUNTED}"));
        Program { name, dep, header, main: &main, value, stays, moved }.check();
    }
}

/// STATED LIMIT, not wanted behaviour. `has` stays for the first error, and
/// the next image has an error inside `has`: its text names `detail`, which
/// moved. No unit that moves is around that place. What would have to stay
/// is what the staying text names (WP-757).
#[test]
fn limit_an_error_inside_what_stays_holds_back_all() {
    let has = "#include <type_traits>
namespace legacy {
struct Meta { int n = 1; };
namespace md {
namespace detail {
template <class V, class M> struct Valid { static const bool value = std::is_same<V, int>::value; };
}
template <class X, class Y>
inline std::enable_if_t<detail::Valid<X, Y>::value, bool>
has(Y &&m) { return CALL()().n + sizeof(X) > 0 && m; }
}
inline int apart() { return 8; }
}\n";
    let has_main =
        "int main() { legacy::Meta t; return legacy::md::has<int>(&t) + legacy::apart(); }\n";
    // The name of the enumerator is pasted.
    let switch = "namespace legacy {
enum Kind { KNode = 3 };
#define KIND(C) K##C
inline int kind() { return CALL()().n + KIND(Node); }
inline int apart() { return 8; }
}\n";
    let switch_main = "int main() { return legacy::kind() + legacy::apart(); }\n";
    for (name, header, main, value, stays) in [
        (
            "inside",
            has,
            has_main,
            9,
            [
                "diagnostic: legacy::md::has",
                "diagnostic: use of undeclared identifier 'detail': all that m.cpp reads: \
                 legacy::Meta; legacy::apart(); legacy::md::detail::Valid",
            ],
        ),
        (
            "inside-pasted",
            switch,
            switch_main,
            12,
            [
                "diagnostic: legacy::kind()",
                "diagnostic: use of undeclared identifier 'KNode': all that m.cpp reads: \
                 legacy::Kind; legacy::apart()",
            ],
        ),
    ] {
        Program { name, dep: "", header, main, value, stays: &stays, moved: [0, 0] }.check();
    }
}
