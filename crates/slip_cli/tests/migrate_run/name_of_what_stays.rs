//! A read-only header declares a function or a class in the namespace that is
//! moved into, with the name of an entity that is moved. Where a use would then
//! mean the read-only one, the entity stays, and the use names it in full. Only
//! the judged search does so. What it publishes returns the same value as the
//! sources, with Clang, GCC 14 and GCC 13, as C++17, C++20 and C++23.
use std::collections::BTreeSet;

use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::{control, same_value, stays};
use super::{get_field, get_str, get_u64};

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const JUDGED: &[&str] = &["--judged-control"];

/// The destination's function takes a `char` as it is.
const DEP: &str = "#pragma once\nnamespace acme { inline int digit(char) { return 50; } }\n";
const OWN: &str = "#pragma once\nnamespace legacy {\n\
    inline int digit(unsigned char) { return 7; }\ninline int extra() { return 0; }\n}\n";
const HEADERS: &str = "#include \"own.h\"\n#include \"dep/d.h\"\n";
const DIGIT: &str = "legacy::digit(unsigned char)";

struct Program<'a> {
    name: &'a str,
    /// `m.cpp`, after [`HEADERS`].
    main: &'a str,
    /// The other files. [`DEP`] and [`OWN`] are there if no file replaces them.
    files: &'a [(&'a str, &'a str)],
    /// The stays that the search chose, in order, with the reason.
    stays: &'a [(&'a str, &'a str)],
    /// All that stays, and how many units move.
    held: (&'a [&'a str], u64),
    /// Lines of the image.
    image: &'a [&'a str],
}

impl Program<'_> {
    fn run(&self, standard: &str, options: &[&str]) -> Run {
        let mode = options.first().map_or("ordinary", |option| &option[2..]);
        let tag = format!("stays-{}-{mode}-{standard}", self.name);
        let main = format!("{HEADERS}{}", self.main);
        let own = |name| self.files.iter().any(|(file, _)| *file == name);
        let defaults = [("dep/d.h", DEP), ("own.h", OWN)];
        let defaults = defaults.into_iter().filter(|(name, _)| !own(*name));
        let files: Vec<_> = defaults.chain(self.files.iter().copied()).collect();
        let flags = [&*format!("-std={standard}")];
        let run = migrate_limited("40", &flags, &tag, &main, &files, "", options);
        same_value(standard, &run.root, &run.summary, 7);
        run
    }

    /// The judged search, as each standard.
    fn judged(&self) {
        for standard in STANDARDS {
            let run = self.run(standard, JUDGED);
            let tag = format!("{} {standard}: {}", self.name, run.patch);
            let chosen = stays(&run.summary);
            let chosen: Vec<_> =
                chosen.iter().map(|(units, why, _)| (units.join("; "), *why)).collect();
            let chosen: Vec<_> = chosen.iter().map(|(units, why)| (&**units, *why)).collect();
            assert_eq!(chosen, self.stays, "{tag}");
            let census = get_field(&run.summary, "stayer_census").unwrap();
            let held: Vec<_> =
                rows(census, "rows").iter().map(|row| get_str(row, "name").unwrap()).collect();
            assert_eq!((&*held, get_u64(census, "movers").unwrap()), self.held, "{tag}");
            let stop = if self.held.1 == 0 { "rejected" } else { "refusal_free" };
            assert_eq!(run.stop(), stop, "{tag}");
            for line in self.image {
                assert!(run.patch.lines().any(|l| l.strip_prefix('+') == Some(*line)), "{tag}");
            }
        }
    }

    /// The other two modes hold no entity back, and write no full name.
    /// `changed` has the files that each writes.
    fn others(&self, changed: [&[&str]; 2]) {
        for standard in STANDARDS {
            for (options, changed) in [&[][..], &["--site-ladders"]].into_iter().zip(changed) {
                let run = self.run(standard, options);
                let files = run.patch.lines().filter_map(|line| line.strip_prefix("+++ "));
                let files: Vec<_> =
                    files.map(|f| f.rsplit_once("src/").map_or(f, |(_, f)| f)).collect();
                assert_eq!(files, changed, "{} {standard} {options:?}", self.name);
                assert!(!run.patch.contains("+legacy::digit("), "{}", run.patch);
            }
        }
    }
}

const FILE: Program<'_> = Program {
    name: "file",
    main: "using namespace legacy;\n\
        static int scan(const char *I) { return digit(*I) + extra(); }\n\
        int main() { return scan(\"1\"); }\n",
    files: &[],
    stays: &[(DIGIT, "binding")],
    held: (&[DIGIT], 1),
    image: &["static int scan(const char *I) { return legacy::digit(*I) + extra(); }"],
};

const CLASS: &str = "#pragma once\nnamespace legacy {\n\
    inline int digit(unsigned char) { return 7; }\ninline int extra() { return 0; }\n\
    class M { public: int a(const char *I); int b(const char *I); };\n}\n";

/// The class moves, and only the function that its members call stays.
const MEMBER: Program<'_> = Program {
    name: "member",
    main: "using namespace legacy;\n\
        int M::a(const char *I) { return digit(*I) + extra(); }\n\
        int main() { return M().a(\"1\"); }\n",
    files: &[("own.h", CLASS)],
    stays: &[(DIGIT, "binding")],
    held: (&[DIGIT], 2),
    image: &["int M::a(const char *I) { return ::legacy::digit(*I) + extra(); }"],
};

/// One call is qualified, so it is edited, and the other one is not.
const BOTH: Program<'_> = Program {
    name: "both",
    main: "int legacy::M::a(const char *I) { return legacy::digit(*I) + legacy::extra(); }\n\
        using namespace legacy;\n\
        int M::b(const char *I) { return digit(*I) + extra(); }\n\
        int main() { return M().a(\"1\") + M().b(\"1\") - 7; }\n",
    files: &[("own.h", CLASS)],
    stays: &[(DIGIT, "binding")],
    held: (&[DIGIT], 2),
    image: &[
        "int acme::M::a(const char *I) { return legacy::digit(*I) + acme::extra(); }",
        "int M::b(const char *I) { return ::legacy::digit(*I) + extra(); }",
    ],
};

#[test]
fn a_function_that_stays_is_named_in_full() {
    FILE.judged();
    FILE.others([&[], &[]]);
}

#[test]
fn a_class_moves_without_the_function_that_its_member_calls() {
    MEMBER.judged();
    MEMBER.others([&[], &["m.cpp", "own.h"]]);
}

#[test]
fn an_edited_and_an_unedited_call_hold_the_same_function() {
    BOTH.judged();
    BOTH.others([&["m.cpp", "own.h"], &["m.cpp", "own.h"]]);
}

/// Beside a nearer namespace of the old name the text needs its leading `::`.
#[test]
fn a_nearer_namespace_of_the_old_name_takes_the_rooted_text() {
    Program {
        name: "nearer",
        main: "namespace app { namespace legacy { inline int digit(int) { return 90; } }\n\
            using namespace ::legacy;\n\
            static int scan(const char *I) { return digit(*I) + extra(); } }\n\
            int main() { return app::scan(\"1\"); }\n",
        image: &["static int scan(const char *I) { return ::legacy::digit(*I) + extra(); } }"],
        ..FILE
    }
    .judged();
}

/// The text stands where the call does: in a default argument, and in a body
/// that moves. A directive in a block gets no second one beside it, so the call
/// of what stays is left alone and the other one is written in full.
#[test]
fn the_text_stands_in_a_block_a_default_argument_and_a_moving_body() {
    let block = "static int scan(const char *I) {\nusing namespace legacy;\n\
        return digit(*I) + extra();\n}\nint main() { return scan(\"1\"); }\n";
    let default = "using namespace legacy;\n\
        static int scan(const char *I, int v = digit('1')) { return *I ? v + extra() : 0; }\n\
        int main() { return scan(\"1\"); }\n";
    for (name, main, line) in [
        ("block", block, "return digit(*I) + ::acme::extra();"),
        (
            "default",
            default,
            "static int scan(const char *I, int v = legacy::digit('1')) { return *I ? v + extra() : 0; }",
        ),
    ] {
        Program { name, main, image: &[line], ..FILE }.judged();
    }
    let own = "#pragma once\n#include \"dep/d.h\"\nnamespace legacy {\n\
        inline int digit(unsigned char) { return 7; }\ninline int extra() { return 0; }\n\
        class M { public: int run(const char *I) { return digit(*I) + extra(); } };\n}\n";
    Program {
        name: "body",
        main: "int main() { return legacy::M().run(\"1\"); }\n",
        files: &[("own.h", own)],
        held: (&[DIGIT], 2),
        image: &[
            "class M { public: int run(const char *I) { return ::legacy::digit(*I) + extra(); } };",
        ],
        ..FILE
    }
    .judged();
}

#[test]
fn a_function_template_that_stays_is_named_in_full() {
    Program {
        name: "template",
        main: "using namespace legacy;\n\
            static int scan(const char *I) { return digit(*I, 0) + extra(); }\n\
            int main() { return scan(\"1\"); }\n",
        files: &[
            (
                "own.h",
                "#pragma once\nnamespace legacy {\n\
                 template <class T> int digit(T, long) { return 7; }\n\
                 inline int extra() { return 0; }\n}\n",
            ),
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { inline int digit(char, int) { return 50; } }\n",
            ),
        ],
        stays: &[("legacy::digit", "binding")],
        held: (&["legacy::digit"], 1),
        image: &["static int scan(const char *I) { return legacy::digit(*I, 0) + extra(); }"],
    }
    .judged();
}

/// The text is that of the entity which the name found, also if a third
/// namespace has the name. A function that no namespace holds has the `::` alone,
/// and nothing has to stay for it.
#[test]
fn the_text_names_what_the_call_found_before() {
    Program {
        name: "third",
        main: "namespace other { inline int digit(char) { return 60; } }\n\
            using namespace legacy;\n\
            static int scan(const char *I) { return digit(*I) + extra(); }\n\
            int main() { return scan(\"1\"); }\n",
        ..FILE
    }
    .judged();
    Program {
        name: "global",
        main: "static int digit(int) { return 7; }\nusing namespace legacy;\n\
            static int scan(const char *I) { return digit(*I) + extra(); }\n\
            int main() { return scan(\"1\"); }\n",
        files: &[(
            "own.h",
            "#pragma once\nnamespace legacy {\ninline int digit(unsigned char) { return 61; }\n\
             inline int extra() { return 0; }\n}\n",
        )],
        stays: &[],
        held: (&[], 2),
        image: &["static int scan(const char *I) { return ::digit(*I) + extra(); }"],
    }
    .judged();
}

/// The names of the calls are not of the namespace that moves, and after the move
/// a better function of the destination hides them or takes the call. Where
/// lookup by name found the function, it is written in full, and argument lookup
/// adds what it added before. A function that only the arguments find has no
/// text, though another one of the name has: `::g` would be 61. Its caller stays.
#[test]
fn a_name_of_no_moving_namespace_is_written_only_where_it_was_found() {
    let dep = "#pragma once\nstruct A { operator char() const { return 1; } };\nnamespace acme {\n\
        template <class T> int g(T &&) { return 50; }\ninline int g(char) { return 50; }\n}\n\
        namespace vendor { inline int g(int) { return V; } }\n\
        namespace lib { struct B : A { }; inline int g(const B &) { return L; } }\n";
    let lib = "namespace own { struct B : A { }; inline int g(const B &) { return 7; } }\n";
    let friend = "struct F : A { friend int g(const F &) { return 7; } };\n";
    let other = "inline int g(int) { return 61; }\n";
    let outside = "using namespace vendor;\n";
    let text = |call: &str| format!("namespace acme {{ int u() {{ return {call}; }} }}");
    for (name, [vendor, by_argument], before, call, written) in [
        ("global", ["61", "61"], "inline int g(int) { return 7; }\n", "g('1')", Some("::g('1')")),
        (
            "global-and-argument",
            ["61", "61"],
            "struct B : A { };\ninline int g(const B &) { return 7; }\n\
             inline int g(int) { return 61; }\n",
            "g(B())",
            Some("::g(B())"),
        ),
        ("vendor", ["7", "61"], outside, "g('1')", Some("vendor::g('1')")),
        ("argument-own", ["61", "61"], &format!("{lib}{other}"), "g(own::B())", None),
        ("argument-friend", ["61", "61"], &format!("{friend}{other}"), "g(F())", None),
        ("argument-vendor", ["61", "7"], outside, "g(lib::B())", None),
        ("argument-alone", ["61", "7"], "", "g(lib::B())", None),
    ] {
        let dep = dep.replace("return V", &format!("return {vendor}"));
        let dep = dep.replace("return L", &format!("return {by_argument}"));
        let main = format!(
            "{before}namespace legacy {{ int u() {{ return {call}; }} }}\n\
             int main() {{ return legacy::u() + legacy::extra(); }}\n"
        );
        let own =
            ("own.h", "#pragma once\nnamespace legacy { inline int extra() { return 0; } }\n");
        let line = written.map(text);
        Program {
            name,
            main: &main,
            files: &[own, ("dep/d.h", &dep)],
            stays: if written.is_some() { &[] } else { &[("legacy::u()", "finding")] },
            held: if written.is_some() { (&[], 2) } else { (&["legacy::u()"], 1) },
            image: &line.iter().map(|line| &**line).collect::<Vec<_>>(),
        }
        .judged();
    }
}

/// All the names that a rejection refutes step at once, so their number costs
/// nothing: each program is published by its second judgment.
#[test]
fn many_hidden_names_cost_one_judgment() {
    for count in [1, 20] {
        let list = |text: &dyn Fn(usize) -> String| (0..count).map(text).collect::<String>();
        let dep = list(&|k| format!("inline int g{k}(char) {{ return 50; }}\n"));
        let dep = format!("#pragma once\nnamespace acme {{\n{dep}}}\n");
        let before =
            list(&|k| format!("inline int g{k}(int) {{ return {}; }}\n", 7 * (k == 0) as u8));
        let users = list(&|k| format!("int u{k}() {{ return g{k}('1'); }}\n"));
        let sum = list(&|k| format!("+ legacy::u{k}()"));
        let main =
            format!("{before}namespace legacy {{\n{users}}}\nint main() {{ return {sum}; }}\n");
        let name = format!("many-{count}");
        let own = ("own.h", "#pragma once\n");
        let program = Program {
            name: &name,
            main: &main,
            files: &[own, ("dep/d.h", &dep)],
            stays: &[],
            held: (&[], count as u64),
            image: &["int u0() { return ::g0('1'); }"],
        };
        program.judged();
        let run = program.run("c++23", JUDGED);
        assert_eq!(get_u64(control(&run.summary), "judgments"), Some(2), "{count}");
    }
}

/// The function that calls `pick` stays, because `acme` declares a better one.
/// Its call of `weigh` needs the header's `Unit` in full, as in the image before
/// the function stayed. No other file reads that header, and what the reader
/// says there is an error that hides the name. So the text is asked for again.
const AFTER_A_STAY: Program<'_> = Program {
    name: "after-a-stay",
    main: "int main() { return legacy::footprint(); }\n",
    files: &[
        ("own.h", "#pragma once\nnamespace legacy { int footprint(); }\n"),
        (
            "dep/d.h",
            "#pragma once\nstruct Unit { char text[7]; };\n\
             namespace lib { struct Arg { }; int pick(Arg, long); }\n\
             namespace acme { struct Unit { char text[3]; }; int pick(lib::Arg, int); }\n",
        ),
        (
            "w.h",
            "#pragma once\n#include \"own.h\"\n#include \"dep/d.h\"\nnamespace legacy {\n\
             template <class T> struct Tag { int bytes() const { return sizeof(T); } };\n\
             inline int weigh(Tag<Unit> t) { return t.bytes(); }\n}\n",
        ),
        (
            "r.cpp",
            "#include \"w.h\"\nint lib::pick(Arg, long) { return 0; }\n\
             int acme::pick(lib::Arg, int) { return 100; }\nnamespace legacy {\n\
             int footprint() { return weigh(Tag<Unit>{}) + pick(lib::Arg{}, 1); }\n}\n",
        ),
    ],
    stays: &[("legacy::footprint()", "finding")],
    held: (&["legacy::footprint()"], 2),
    image: &["inline int weigh(Tag<::Unit> t) { return t.bytes(); }"],
};

#[test]
fn a_full_name_is_asked_for_again_after_another_entity_stays() {
    AFTER_A_STAY.judged();
}

/// STATED LIMIT, not wanted behaviour. `Unit` in the body of the function that
/// stays means the same class with and without the `::`. All the names that the
/// error hides get their full name at once.
#[test]
fn limit_a_body_that_stays_gets_a_full_name_without_need() {
    let text = "::acme::weigh(::acme::Tag<::Unit>{}) + pick(lib::Arg{}, 1); }";
    let line = format!("int footprint() {{ return {text}");
    Program { image: &[&line], ..AFTER_A_STAY }.judged();
}

/// A search that asks again for full names, and one with a chain of stays, end
/// at each limit of judgments. A limit that is too low publishes nothing. No
/// entity is held twice.
#[test]
fn the_budget_ends_a_search_that_writes_full_names_again() {
    let chain = "namespace acme { struct E { }; }\nnamespace legacy {\n\
        template <class T> concept C = requires (const T &t) { probe(t, 0); };\n\
        int probe(const acme::E &, int);\n\
        template <class T> int f(T) { return 7; }\ntemplate <C T> int f(T) { return 50; }\n\
        int g() { return f(acme::E{}); }\n}\nint main() { return legacy::g(); }\n";
    let chain = Program { name: "chain", main: chain, ..FILE };
    for (program, needed, publishes) in [(&AFTER_A_STAY, 4, true), (&chain, 4, false)] {
        let main = format!("{HEADERS}{}", program.main);
        let own = |name| program.files.iter().any(|(file, _)| *file == name);
        let defaults = [("dep/d.h", DEP), ("own.h", OWN)];
        let defaults = defaults.into_iter().filter(|(name, _)| !own(*name));
        let files: Vec<_> = defaults.chain(program.files.iter().copied()).collect();
        for limit in 1..=needed + 1 {
            let tag = format!("stays-budget-{}-{limit}", program.name);
            let rounds = limit.to_string();
            let run = migrate_limited(&rounds, &["-std=c++20"], &tag, &main, &files, "", JUDGED);
            let judged = rows(&run.summary, "judge_passes").len();
            assert_eq!(judged, needed.min(limit), "{tag}: {:?}", run.summary);
            let published = publishes && limit >= needed;
            assert_eq!(run.stop() == "refusal_free", published, "{tag}: {}", run.stop());
            assert_eq!(run.patch.is_empty(), !published, "{tag}: {}", run.patch);
            let mut held = BTreeSet::new();
            for unit in rows(control(&run.summary), "stays").iter().flat_map(|s| rows(s, "units")) {
                // By its key: two overloads are printed alike.
                assert!(held.insert(get_str(unit, "key").unwrap().to_owned()), "{tag}: {unit:?}");
            }
        }
    }
}

/// A namespace that stays, hidden by one of the destination. The name before
/// `::` is written in full. STATED LIMIT: a directive and a using declaration
/// hold the function back instead.
#[test]
fn a_namespace_that_stays_is_written_in_full() {
    let dep = "#pragma once\nnamespace sub { inline int g() { return 7; } }\n\
        namespace acme { namespace sub { inline int g() { return 50; } } }\n";
    let files = [("own.h", "#pragma once\n"), ("dep/d.h", dep)];
    for (name, body, image) in [
        (
            "qualified",
            "return sub::g();",
            Some("namespace acme { int u() { return ::sub::g(); } }"),
        ),
        ("directive", "using namespace sub; return g();", None),
        ("declaration", "using sub::g; return g();", None),
    ] {
        let main = format!(
            "namespace legacy {{ int u() {{ {body} }} }}\nint main() {{ return legacy::u(); }}\n"
        );
        let program = Program { name, main: &main, files: &files, ..FILE };
        if let Some(image) = image {
            Program { stays: &[], held: (&[], 1), image: &[image], ..program }.judged();
            continue;
        }
        for standard in STANDARDS {
            let run = program.run(standard, JUDGED);
            assert_eq!(run.stop(), "base_verified", "{name} {standard}: {:?}", run.summary);
            let held: Vec<_> = stays(&run.summary).into_iter().flat_map(|s| s.0).collect();
            assert_eq!(held, ["legacy::u()"], "{name} {standard}");
            assert!(run.patch.is_empty(), "{name} {standard}: {}", run.patch);
        }
    }
}

/// The class that contains the call is held only where the function cannot be
/// held without it. Here it is a friend of the class.
#[test]
fn a_caller_stays_with_the_function_that_is_its_friend() {
    let own = "#pragma once\n#include \"dep/d.h\"\nnamespace legacy {\n\
        int digit(unsigned char);\nclass M {\nstatic int v() { return 7; }\n\
        friend int digit(unsigned char);\n\
        public: int run(const char *I) { return digit(*I); }\n};\n\
        inline int digit(unsigned char) { return M::v(); }\ninline int extra() { return 0; }\n}\n";
    Program {
        name: "friend",
        main: "int main() { return legacy::M().run(\"1\") + legacy::extra(); }\n",
        files: &[("own.h", own)],
        held: (&[DIGIT, "legacy::M"], 1),
        image: &["int main() { return legacy::M().run(\"1\") + acme::extra(); }"],
        ..FILE
    }
    .judged();
}

/// What the name found need not be of the namespace that moves. The destination
/// holds another namespace `ext`, and the unit that names the outer one moves.
#[test]
fn a_name_that_the_destination_hides_is_written_in_full() {
    let dep = "#pragma once\nnamespace acme { namespace ext { inline int z() { return 9; } } }\n";
    for (name, outer, value) in [
        ("hidden-function", "inline int a() { return 7; }", "a()"),
        ("hidden-enumerator", "enum E { a = 7 };", "a + 0"),
    ] {
        Program {
            name,
            main: &format!(
                "namespace ext {{ {outer} }}\nnamespace legacy {{ int u() {{ return ext::{value}; }} }}\n\
                 int main() {{ return legacy::u(); }}\n"
            ),
            files: &[("dep/d.h", dep)],
            stays: &[],
            held: (&[], 3),
            image: &[&format!("namespace acme {{ int u() {{ return ::ext::{value}; }} }}")],
        }
        .judged();
    }
}

/// A class that stays, since a read-only header declares it, calls a function
/// that moves. The class names it in full where the destination has another one.
#[test]
fn a_class_that_stays_names_the_moved_function_in_full() {
    let dep = format!("{DEP}namespace legacy {{ class K; }}\n");
    for (name, parameter, argument) in
        [("kept-class", "int", "1"), ("kept-class-char", "unsigned char", "'1'")]
    {
        let own = format!(
            "#pragma once\nnamespace legacy {{\ninline int digit({parameter}) {{ return 7; }}\n\
             class K {{ public: int run() {{ return digit({argument}); }} }};\n}}\n"
        );
        let class = format!(
            "}} namespace legacy {{ class K {{ public: int run() \
             {{ return ::acme::digit({argument}); }} }}; }} namespace acme {{"
        );
        Program {
            name,
            main: "int main() { return legacy::K().run(); }\n",
            files: &[("own.h", &own), ("dep/d.h", &dep)],
            stays: &[],
            held: (&[], 1),
            image: &[&class],
        }
        .judged();
    }
}

/// The other file that moves in the programs below.
const Z: (&str, &str) = (
    "z.cpp",
    "namespace legacy { inline int o() { return 3; } }\nint z() { return legacy::o(); }\n",
);
const ONE: (&str, &str) = (
    "own.h",
    "#pragma once\nnamespace legacy {\ninline int digit(unsigned char) { return 7; }\n}\n",
);

/// Two files read the call from one header. In the first program one of them
/// keeps the name and the other has to write it, and the text of the one that
/// writes is right in both. In the second one they mean two functions by the
/// name, and `legacy::digit` is the right one in each: beside the nearer
/// namespace of the old name it is not the function that stays.
#[test]
fn one_text_serves_two_files_that_read_the_call() {
    let first = "using namespace legacy;\n#include \"scan.h\"\nint two();\n\
        int main() { return scan(\"1\") + two() - 7; }\n";
    let second = format!(
        "{HEADERS}namespace legacy {{\n#include \"scan.h\"\n}}\n\
        int two() {{ return legacy::scan(\"1\"); }}\n"
    );
    let nearer = format!(
        "{HEADERS}namespace app {{\n\
        namespace legacy {{ inline int digit(unsigned char) {{ return 3; }} }}\n\
        using namespace legacy;\n#include \"scan.h\"\n}}\n\
        int two() {{ return app::scan(\"1\") + 4; }}\n"
    );
    let scan = ("scan.h", "inline int scan(const char *I) { return digit(*I); }\n");
    for (name, second, why, movers, line) in [
        ("two-readers", &second, "binding", 2, "return ::legacy::digit(*I);"),
        ("two-functions", &nearer, "inputs", 1, "return legacy::digit(*I);"),
    ] {
        Program {
            name,
            main: first,
            files: &[ONE, scan, ("n.cpp", second), Z],
            stays: &[(DIGIT, why)],
            held: (&[DIGIT], movers),
            image: &[&format!("inline int scan(const char *I) {{ {line} }}")],
        }
        .judged();
    }
}

impl Program<'_> {
    /// No mode writes a full name, and the judged search publishes nothing.
    fn refused(&self) {
        for standard in STANDARDS {
            for options in [JUDGED, &[], &["--site-ladders"]] {
                let run = self.run(standard, options);
                let tag = format!("{} {standard} {options:?}: {}", self.name, run.patch);
                assert!(!run.patch.contains("legacy::digit("), "{tag}");
                if options == JUDGED {
                    assert_eq!((run.stop(), &*run.patch), ("rejected", ""), "{tag}");
                    let chosen = stays(&run.summary);
                    let chosen: Vec<_> =
                        chosen.iter().map(|(units, why, _)| (units[0], *why)).collect();
                    assert_eq!(chosen, self.stays, "{tag}");
                }
            }
        }
    }
}

const REFUSED: Program<'_> = Program {
    name: "",
    main: "",
    files: &[ONE, Z],
    stays: &[(DIGIT, "inputs")],
    held: (&[], 0),
    image: &[],
};

/// The entity that stays is not what the call found, or the two readers of the
/// call found two functions that no one text names.
#[test]
fn a_text_that_names_another_function_is_not_published() {
    let third = "namespace third { inline int digit(char) { return 3; } }\n\
        using namespace third;\n#include \"scan.h\"\nint two() { return scan(\"1\"); }\n";
    Program {
        name: "two-texts",
        main: "using namespace legacy;\n#include \"scan.h\"\nint two();\n\
            int main() { return scan(\"1\") + two() - 3; }\n",
        files: &[
            ONE,
            ("scan.h", "#pragma once\nstatic int scan(const char *I) { return digit(*I); }\n"),
            ("n.cpp", third),
            Z,
        ],
        ..REFUSED
    }
    .refused();
    // The arguments found the function, and `legacy::digit` takes them too.
    Program {
        name: "found-by-arguments",
        main: "struct A { operator char() const { return 1; } };\n\
            namespace lib { struct B : A { }; inline int digit(const B &) { return 7; } }\n\
            using namespace legacy;\nstatic int scan() { return digit(lib::B()); }\n\
            int main() { return scan(); }\n",
        files: &[
            ("own.h", "#pragma once\nnamespace legacy {\ninline int digit(unsigned char) { return 61; }\n}\n"),
            (
                "dep/d.h",
                "#pragma once\nnamespace lib { struct B; }\n\
                 namespace acme { inline int digit(char) { return 50; }\n\
                 int digit(const lib::B &, ...); }\n",
            ),
            Z,
        ],
        ..REFUSED
    }
    .refused();
}

/// STATED LIMITS, not wanted behaviour. Nothing gives these calls a full name.
/// In a template body the front end does not spell a call that can still find a
/// function by its arguments, and the second program shows why: one of its two
/// instantiations does. A name that a macro writes gets no text. The function
/// of an inline namespace has more than one full name, and none is offered.
#[test]
fn a_call_without_a_full_name_publishes_nothing() {
    const SCAN: &str = "static int scan(const char *I)";
    let template = "using namespace legacy;\n\
        template <class T> static int scan(const T *I) { return digit(*I); }\n\
        int main() { return scan(\"1\"); }\n";
    let by_arguments = "namespace lib { struct B { }; inline int digit(const B &) { return 3; } }\n\
        using namespace legacy;\n\
        template <class T> static int scan(const T &t) { return digit(t); }\n\
        int main() { return scan(lib::B()) + scan('x') - 3; }\n";
    let body = format!(
        "using namespace legacy;\n#define DIGIT(X) digit(X)\n\
         {SCAN} {{ return DIGIT(*I); }}\nint main() {{ return scan(\"1\"); }}\n"
    );
    let argument = format!(
        "using namespace legacy;\n#define ID(X) (X)\n\
         {SCAN} {{ return ID(digit(*I)); }}\nint main() {{ return scan(\"1\"); }}\n"
    );
    for (name, main) in [
        ("template-body", template),
        ("template-by-arguments", by_arguments),
        ("macro-body", &body),
        ("macro-argument", &argument),
    ] {
        Program { name, main, ..REFUSED }.refused();
    }
    let inline = "#pragma once\nnamespace legacy {\n\
        inline namespace v1 { inline int digit(unsigned char) { return 7; } }\n}\n";
    Program {
        name: "inline-namespace",
        main: &format!(
            "using namespace legacy;\n{SCAN} {{ return digit(*I); }}\n\
             int main() {{ return scan(\"1\"); }}\n"
        ),
        files: &[("own.h", inline), Z],
        stays: &[(DIGIT, "binding")],
        ..REFUSED
    }
    .refused();
}
