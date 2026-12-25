//! WP-791. An unqualified friend of a class under `--from` finds an entity of
//! another namespace: clang's `friend TrailingObjects;` through the injected
//! name of a base class. That entity never moves, so the class has no side to
//! share with it. If the class stayed, the entity was in the stay set too, no
//! members row has it, and the whole run ended as `fold_error`.
use std::fs;

use super::wp438_judge::{run_fixture, run_that_stops};
use super::wp571_split::{Run, migrate_limited};
use super::wp584_operators::write_image;
use super::wp636_stays::{gccs, same_value};
use super::*;

/// Whether `X::see(a, 0)` can read the private `n` is what it returns. So each
/// program returns 10 for the class that the friend line names and 1 for a
/// class that it does not name: 12, or 21 with the two exchanged.
const SEE: &str =
    "{ template <class A> static auto see(const A &a, int) -> decltype((void)a.n, 1) { return 1; }
template <class A> static int see(const A &, long) { return 2; } };\n";
const MOVES: &str = "";
/// `away` is defined nowhere, so the class stays.
const STAYS: &str = "int away() const; int use() const { return away(); }";
const PUBLISHED: [&str; 2] = ["refusal_free"; 2];

#[derive(Clone, Copy)]
struct Program {
    name: &'static str,
    /// Text of `namespace acme` and after it, in the read-only header.
    there: &'static str,
    /// Text of the old namespace before the class.
    before: &'static str,
    /// The class up to its base list, and the friend line.
    head: &'static str,
    friend: &'static str,
    /// The class that the friend line names, and one that it does not name.
    named: [&'static str; 2],
}

const RESIDENT: Program = Program {
    name: "using-declaration",
    there: "",
    before: "using other::Resident;",
    head: "class Args",
    friend: "friend Resident;",
    named: ["other::Resident", "acme::Plain"],
};

/// Each way an unqualified friend line finds an entity of another namespace.
const FORMS: &[Program] = &[
    Program {
        name: "injected-template",
        before: "",
        head: "class Args : acme::Trailing<Args, Token>",
        friend: "friend Trailing;",
        named: ["acme::Trailing<Args, Token>", "acme::Plain"],
        ..RESIDENT
    },
    Program {
        name: "injected-template-id",
        before: "",
        head: "class Args : acme::Trailing<Args, Token>",
        friend: "friend Trailing<Args, Token>;",
        named: ["acme::Trailing<Args, Token>", "acme::Plain"],
        ..RESIDENT
    },
    Program {
        name: "injected-class",
        before: "",
        head: "class Args : acme::Plain",
        friend: "friend Plain;",
        named: ["acme::Plain", "other::Resident"],
        ..RESIDENT
    },
    RESIDENT,
    Program { name: "directive", before: "using namespace other;", ..RESIDENT },
    Program {
        name: "alias",
        before: "using Res = other::Resident;",
        friend: "friend Res;",
        ..RESIDENT
    },
    // The next two have no unit key. Under `--from` such a friend pins its class.
    Program {
        name: "no-name",
        there: "} namespace other { inline struct BODY object; using Un = decltype(object);",
        before: "using other::Un;",
        friend: "friend Un;",
        named: ["other::Un", "acme::Plain"],
        ..RESIDENT
    },
    Program {
        name: "unnamed-namespace",
        there: "} namespace other { namespace { struct Hidden SEE; }",
        before: "using other::Hidden;",
        friend: "friend Hidden;",
        named: ["other::Hidden", "acme::Plain"],
        ..RESIDENT
    },
    // An owned file declares it, and it moves no more than a read-only one.
    Program {
        name: "owned-elsewhere",
        before: "} namespace third { struct Mine SEE } namespace legacy { using third::Mine;",
        friend: "friend Mine;",
        named: ["third::Mine", "acme::Plain"],
        ..RESIDENT
    },
];

fn see(text: &str) -> String {
    let body = SEE.trim_end().trim_end_matches(';');
    text.replace("SEE;", SEE).replace("SEE", SEE).replace("BODY", body)
}

fn files(p: &Program, body: &str) -> [(&'static str, String); 2] {
    let Program { there, before, head, friend, .. } = p;
    let dep = format!(
        "#pragma once\nnamespace other {{ struct Resident SEE }}\nnamespace acme {{\n\
         template <class B, class T> struct Trailing SEE\nstruct Plain SEE\n\
         inline int stayer() {{ return 2; }}\n{there}\n}}\n"
    );
    let own = format!(
        "#pragma once\n#include \"dep/d.h\"\nnamespace legacy {{\n\
         inline int stayer() {{ return 1; }}\nstruct Token {{ int t; }};\n{before}\n\
         {head} {{\n{friend}\nint n;\npublic:\nexplicit Args(int k) : n(k) {{}}\n{body}\n}};\n}}\n"
    );
    [("dep/d.h", see(&dep)), ("a.h", see(&own))]
}

fn main_of(p: &Program) -> String {
    let [friend, other] = p.named;
    format!(
        "#include \"a.h\"\nusing namespace legacy;\n\
         int main() {{ Args a(4); return {friend}::see(a, 0) * 10 + {other}::see(a, 0); }}\n"
    )
}

/// The option of each mode, and its limit of rounds.
const MODES: [(&str, &str, &str); 2] =
    [("engine", "--judged-control", "40"), ("ladders", "--site-ladders", "20")];

const STANDARDS: [&str; 2] = ["c++20", "c++23"];

/// Runs the program in both modes at both standards. `ends` is how the engine
/// and the ladders end, and `refusal_free` is the one end that publishes.
fn ends(p: &Program, body: &str, ends: [&str; 2], value: i32) -> Vec<Run> {
    ends_at(&STANDARDS, p, body, ends, value)
}

fn ends_at(standards: &[&str], p: &Program, body: &str, ends: [&str; 2], value: i32) -> Vec<Run> {
    let files = files(p, body);
    let files: Vec<_> = files.iter().map(|(path, text)| (*path, &**text)).collect();
    let tag = format!("{}-{}", p.name, if body.is_empty() { "moves" } else { "stays" });
    run_all(standards, &tag, &main_of(p), &files, ends, value)
}

fn run_all(
    standards: &[&str],
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    ends: [&str; 2],
    value: i32,
) -> Vec<Run> {
    let mut runs = Vec::new();
    for &standard in standards {
        for ((mode, option, rounds), end) in MODES.into_iter().zip(ends) {
            let at = format!("wp791-{tag}-{mode}-{standard}");
            let options = ["--closed-world", option];
            let flags = [&*format!("-std={standard}")];
            let run = migrate_limited(rounds, &flags, &at, main, files, "", &options);
            assert_eq!(run.stop(), end, "{at}: {}\n{:?}", run.patch, run.summary);
            same_value(standard, &run.root, &run.summary, value);
            runs.push(run);
        }
    }
    runs
}

/// The namespace that `what` is written in, in the file that [`same_value`] built.
/// The file opens namespaces one by one, each with its bracket on the same line.
fn home(run: &Run, file: &str, what: &str) -> String {
    let text = fs::read_to_string(run.root.join("image").join(file)).unwrap();
    let at = text.find(what).unwrap_or_else(|| panic!("no {what} in {text}"));
    let opened = text[..at].rsplit("namespace ").find_map(|rest| rest.split_once(" {"));
    opened.unwrap().0.to_owned()
}

/// The run ended as `fold_error` where the class stays.
#[test]
fn wp791_a_class_stays_without_the_unit_that_its_friend_finds() {
    for p in FORMS {
        for run in ends_at(&["c++17", "c++20", "c++23"], p, STAYS, PUBLISHED, 12) {
            assert_eq!(home(&run, "a.h", "class Args"), "legacy", "{}: {}", p.name, run.patch);
        }
    }
}

/// The class that moves befriends the same entity as before.
#[test]
fn wp791_a_class_moves_without_the_unit_that_its_friend_finds() {
    for p in FORMS {
        for run in ends(p, MOVES, PUBLISHED, 12) {
            assert_eq!(home(&run, "a.h", "class Args"), "acme", "{}: {}", p.name, run.patch);
        }
    }
}

/// Another `Resident` that the line would name from the new place.
const DECOY: Program = Program {
    there: "struct Resident SEE",
    named: ["other::Resident", "acme::Resident"],
    ..RESIDENT
};

/// WRONG TWINS, with the class held and moved: with the line as it was, the
/// moved class befriends the other class, and the program returns 21. The engine
/// writes the path of the friend in the line, and publishes.
///
/// LIMIT: the ladders have no such form and publish nothing beside a class of
/// that name in the destination.
#[test]
fn wp791_the_friend_is_the_same_beside_one_of_that_name_in_the_destination() {
    let global = Program {
        name: "global",
        there: "} struct Resident SEE namespace acme {",
        named: ["other::Resident", "::Resident"],
        ..DECOY
    };
    for body in [STAYS, MOVES] {
        let p = Program { name: "destination", ..DECOY };
        ends(&p, body, ["refusal_free", "base_verified"], 12);
        ends(&global, body, PUBLISHED, 12);
    }
}

/// WRONG TWINS that no edit can cure: a macro of the read-only header writes
/// the friend line. The engine then finds a plan in which the line keeps what
/// it names, and else nothing is published.
#[test]
fn wp791_a_friend_line_from_a_read_only_macro_keeps_its_class() {
    let p = |name, there, named| Program { name, there, friend: "DEP_FRIEND", named, ..DECOY };
    let decoy = "#define DEP_FRIEND friend Resident;\nstruct Resident SEE";
    let named = ["other::Resident", "acme::Resident"];
    let destination = p("macro-destination", decoy, named);
    let alone = p("macro", "#define DEP_FRIEND friend Resident;", RESIDENT.named);
    let global = "#define DEP_FRIEND friend Resident;\n} struct Resident SEE namespace acme {";
    let global = p("macro-global", global, ["other::Resident", "::Resident"]);
    for body in [STAYS, MOVES] {
        ends(&destination, body, ["refusal_free", "base_verified"], 12);
        let end = if body == STAYS { ["base_verified"; 2] } else { PUBLISHED };
        ends(&alone, body, end, 12);
        ends(&global, body, end, 12);
    }
}

/// A `friend class` line does not see the injected name of the base. It
/// declares a class of its own beside `Args`, so `acme::Plain` has no access,
/// and the line would name that one from the new place. The class stays with
/// the name that it declares.
#[test]
fn wp791_a_friend_class_line_still_ties_the_class_that_it_declares() {
    let p = Program {
        name: "friend-class",
        before: "",
        friend: "friend class Plain;",
        named: ["acme::Plain", "other::Resident"],
        ..RESIDENT
    };
    for body in [STAYS, MOVES] {
        for run in ends(&p, body, PUBLISHED, 22) {
            assert_eq!(home(&run, "a.h", "class Args"), "legacy", "{}", run.patch);
        }
    }
}

/// A read-only file declares the entity in the old namespace. It has a side,
/// the old one, and the class shares it: from the new place the line would
/// name `acme::Resident`.
#[test]
fn wp791_a_dependency_in_the_old_namespace_still_holds_the_class() {
    let p = Program {
        name: "old-namespace",
        there: "struct Resident SEE } namespace legacy { struct Resident SEE",
        before: "",
        named: ["legacy::Resident", "acme::Resident"],
        ..DECOY
    };
    for body in [STAYS, MOVES] {
        for run in ends(&p, body, PUBLISHED, 12) {
            assert_eq!(home(&run, "a.h", "class Args"), "legacy", "{}", run.patch);
        }
    }
}

/// One C function has declarations in more than one scope, and the friend
/// declares it once more. One of them is under `--from`, so the function has a
/// side: the class stays with it, and `Other` moves. The answer may not depend
/// on which declaration comes first.
///
/// Without the tie the function moves alone. Clang takes the friend of the old
/// class for the function of the new namespace, and the value is the same. GCC
/// does not: `'int legacy::A::v' is private within this context`. So the image
/// is wrong under GCC, and verify accepts it. With GCC as the compiler of the
/// build, the second judge of WP-713 refuses such an image, because it does not
/// compile. The assertion of that comes with WP-713.
#[test]
fn wp791_a_c_function_with_a_name_in_two_scopes_still_holds_the_class() {
    let here = "namespace legacy { extern \"C\" int cf(int); }\n";
    let file = "extern \"C\" int cf(int);\n";
    let third = "namespace third { extern \"C\" int cf(int); }\n";
    let main = "#include \"dep/shape.h\"
namespace legacy { class A { friend int cf(int); int v = 7; }; }
namespace legacy { extern \"C\" int cf(int) { return A{}.v; } }
namespace legacy { struct Other { int v = 7; }; }
int other() { return legacy::Other{}.v; }
int main() { return sizeof(legacy::A) ? legacy::cf(7) : 0; }\n";
    for (tag, dep) in [
        ("c-file", format!("{file}{here}")),
        ("c-third", format!("{third}{here}")),
        ("c-file-after", format!("{here}{file}")),
    ] {
        let files = [("dep/shape.h", &*dep)];
        for run in run_all(&["c++17", "c++20", "c++23"], tag, main, &files, PUBLISHED, 7) {
            for (what, side) in
                [("class A", "legacy"), ("int cf(int) {", "legacy"), ("struct Other", "acme")]
            {
                assert_eq!(home(&run, "m.cpp", what), side, "{tag}: {}", run.patch);
            }
        }
    }
}

/// The owned base that the injected name finds has a side: the two stay or
/// move together.
#[test]
fn wp791_an_owned_base_still_shares_the_side_of_the_class() {
    let p = Program {
        name: "owned-base",
        before: "template <class B, class T> struct Mine SEE",
        head: "class Args : Mine<Args, Token>",
        friend: "friend Mine;",
        named: ["Mine<Args, Token>", "acme::Plain"],
        ..RESIDENT
    };
    for (body, side) in [(STAYS, "legacy"), (MOVES, "acme")] {
        for run in ends(&p, body, PUBLISHED, 12) {
            assert_eq!(home(&run, "a.h", "class Args"), side, "{}", run.patch);
            assert_eq!(home(&run, "a.h", "struct Mine"), side, "{}", run.patch);
        }
    }
}

/// A friend that is a specialization of a function template. Clang 19 rejects
/// the source ("no function template matches"), and GCC finds `other::peek`.
/// So GCC alone builds and runs the source and the image here.
///
/// A class that moves befriends the same specialization. LIMIT: if the class
/// stays, the using-declaration moves away from it, the image has no template
/// for the line, and nothing is published. With another `peek` in the
/// destination the moved line names that one, and the image is refused.
#[test]
fn wp791_a_specialization_of_a_function_as_the_friend() {
    let friend = "friend int peek<Args>(const Args &);";
    let p = Program { name: "peek", before: "using other::peek;", friend, ..RESIDENT };
    let peek = |body: &str| format!("template <class A> int peek(const A &a) {{ return {body}; }}");
    let main = "#include \"a.h\"\nusing namespace legacy;\n\
                int main() { Args a(4); return other::peek(a) + 3; }\n";
    let refused = ["base_verified"; 2];
    for (tag, body, there, end) in [
        ("moves", MOVES, String::new(), PUBLISHED),
        ("stays", STAYS, String::new(), refused),
        ("other-moves", MOVES, peek("9"), refused),
        ("other-stays", STAYS, peek("9"), ["refusal_free", "base_verified"]),
    ] {
        let [(dep, text), (own, header)] = files(&p, body);
        let text =
            text.replace("namespace other {", &format!("namespace other {{ {}", peek("a.n")));
        let text = text.replace("namespace acme {", &format!("namespace acme {{ {there}"));
        run_gcc(&format!("peek-{tag}"), main, &[(dep, &text), (own, &header)], end, 7);
    }
}

/// LIMIT: Clang rejects this source ("declaration conflicts with target of
/// using declaration already in scope"), and so does the front end. GCC takes
/// the friend line for `acme::Trailing`. The run ends as before WP-791.
#[test]
fn wp791_limit_a_friend_template_through_a_using_declaration_ends_the_run() {
    let p = Program {
        name: "template-using",
        before: "using acme::Trailing;",
        friend: "template <class B, class T> friend struct Trailing;",
        named: ["acme::Trailing<Args, Token>", "acme::Plain"],
        ..RESIDENT
    };
    for body in [MOVES, STAYS] {
        let [(dep, text), (own, header)] = files(&p, body);
        let tag = if body == MOVES { "template-using-moves" } else { "template-using-stays" };
        run_gcc(tag, &main_of(&p), &[(dep, &text), (own, &header)], ["fold_error"; 2], 12);
    }
}

/// [`run_all`] for a source that Clang rejects: the values come from GCC alone.
fn run_gcc(tag: &str, main: &str, files: &[(&str, &str)], ends: [&str; 2], value: i32) {
    for standard in STANDARDS {
        for ((mode, option, rounds), end) in MODES.into_iter().zip(ends) {
            let at = format!("{tag} {mode} {standard}");
            let root = test_root(&format!("wp791-{tag}-{mode}-{standard}"));
            let options = ["--closed-world", option];
            let summary = if end == "fold_error" {
                run_that_stops(&root, main, "", files, &options, standard)
            } else {
                run_fixture(&root, rounds, main, "", files, (&options, standard), |_| {})
            };
            let stop = get_str(&summary, "stop_reason").unwrap();
            assert_eq!(stop, end, "{at}: {summary:?}");
            let src = root.join("src");
            let mut trees = vec![src.clone()];
            if stop == "refusal_free" {
                trees.push(write_image(&root, get_str(&summary, "overlay").unwrap()));
            }
            for tree in trees {
                for mut gcc in gccs() {
                    gcc.args([&format!("-std={standard}"), "-w", "-I"]).arg(&tree);
                    gcc.arg("-I").arg(&src);
                    let out = gcc.arg(tree.join("m.cpp")).arg("-o").arg(root.join("prog"));
                    let out = out.output().unwrap();
                    let said = String::from_utf8_lossy(&out.stderr);
                    assert!(out.status.success(), "{at}: {said}");
                    let code = proc::program(root.join("prog")).status().unwrap().code();
                    assert_eq!(code, Some(value), "{at}");
                }
            }
        }
    }
}

/// PROBE: with the base, `friend class Plain;` names the injected name, so
/// `acme::Plain` has access: 12, not 22. Both compilers agree.
#[test]
fn zz_wp791_a_friend_class_line_names_the_injected_name_of_the_base() {
    let plain = Program {
        name: "friend-class-base",
        before: "",
        head: "class Args : acme::Plain",
        friend: "friend class Plain;",
        named: ["acme::Plain", "other::Resident"],
        ..RESIDENT
    };
    for (body, side) in [(STAYS, "legacy"), (MOVES, "acme")] {
        for run in ends_at(&["c++17", "c++20", "c++23"], &plain, body, PUBLISHED, 12) {
            assert_eq!(home(&run, "a.h", "class Args"), side, "{}", run.patch);
        }
    }
}

/// PROBE: the friend line inside a class template. A policy holds the class.
#[test]
fn zz_wp791_the_friend_inside_a_class_template() {
    let forms = [
        Program {
            name: "in-template-injected",
            before: "",
            head: "template <class X> class Args : acme::Trailing<Token, Token>",
            friend: "friend Trailing;",
            named: ["acme::Trailing<Token, Token>", "acme::Plain"],
            ..RESIDENT
        },
        Program { name: "in-template-using", head: "template <class X> class Args", ..RESIDENT },
    ];
    for p in forms {
        let main = main_of(&p).replace("Args a(4)", "Args<int> a(4)");
        for (policy, side) in [("stay legacy::Args\n", "legacy"), ("", "acme")] {
            for standard in ["c++17", "c++20", "c++23"] {
                for (mode, option, rounds) in MODES {
                    let tag = format!("zz791-{}-{side}-{mode}-{standard}", p.name);
                    let files = files(&p, MOVES);
                    let files: Vec<_> = files.iter().map(|(at, text)| (*at, &**text)).collect();
                    let (flag, options) = (format!("-std={standard}"), ["--closed-world", option]);
                    let run =
                        migrate_limited(rounds, &[&flag], &tag, &main, &files, policy, &options);
                    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                    same_value(standard, &run.root, &run.summary, 12);
                    assert_eq!(home(&run, "a.h", "class Args"), side, "{tag}: {}", run.patch);
                }
            }
        }
    }
}

/// PROBE: the last declaration of the C function is outside `--from`. With only
/// the latest one asked, the function moves without its class, verify accepts
/// the image, and g++ rejects it.
#[test]
fn zz_wp791_a_c_function_declared_last_outside_the_old_namespace_holds_the_class() {
    let dep = "namespace legacy { extern \"C\" int cf(int); }\n";
    for (tag, last) in [
        ("c-file-last", "extern \"C\" int cf(int);\n"),
        ("c-third-last", "namespace third { extern \"C\" int cf(int); }\n"),
    ] {
        let main = format!(
            "#include \"dep/shape.h\"
namespace legacy {{ class A {{ friend int cf(int); int v = 7; }}; }}
namespace legacy {{ extern \"C\" int cf(int) {{ return A{{}}.v; }} }}
{last}namespace legacy {{ struct Other {{ int v = 7; }}; }}
int other() {{ return legacy::Other{{}}.v; }}
int main() {{ return sizeof(legacy::A) ? legacy::cf(7) : 0; }}\n"
        );
        let files = [("dep/shape.h", dep)];
        for run in run_all(&["c++17", "c++20", "c++23"], tag, &main, &files, PUBLISHED, 7) {
            for (what, side) in
                [("class A", "legacy"), ("int cf(int) {", "legacy"), ("struct Other", "acme")]
            {
                assert_eq!(home(&run, "m.cpp", what), side, "{tag}: {}", run.patch);
            }
        }
    }
}
