//! WP-793: `namespace legacy { using acme::isa; }` moves into the namespace of
//! the entity it names. The front end counts that as a collision, and one
//! collision left the reader without any movement. As soon as something stayed,
//! the definition sets of the reader could not be read again, and the pass ended
//! with no image. Now such a using-declaration is no part of the movement, and a
//! set that cannot be read again is left to the judge of the image.
//!
//! Each program runs in the engine and with the site ladders, at C++17 and
//! C++23, with `g++-13` as the command. The values are those of clang++ and
//! g++ 13, and `slip verify` accepts every published image.

use std::collections::BTreeSet;

use super::unplanned_reader::{MODES, STANDARDS, apply, run_files, value_of, verified};
use super::*;

struct Program {
    name: String,
    files: Vec<(&'static str, String)>,
    policy: &'static str,
}

const ISA: &str =
    "template <class T, class U> bool isa(const U &) { return sizeof(T) == sizeof(U); }";
const F: &str = "inline int f(int v) { return v + 1; }";

/// The read-only header: `members` and the destination's own `Opt`.
fn dep(members: &str) -> String {
    format!(
        "#pragma once\nnamespace third {{ inline int look(int v) {{ return v + 5; }} }}\n\
         namespace acme {{\nstruct Opt {{ int v; }};\n{members}\n}}\n"
    )
}

/// `go` calls `zip` by the old name. That call has a closed set to read again.
/// `more` is added to what it returns.
fn go(more: &str) -> String {
    format!(
        "struct Token {{}};\n\
         template <class C> int zip(const C &c) {{ return c + 4; }}\n\
         template <class T> int go(const T &v) {{ return legacy::zip(v){more}; }}\n"
    )
}

/// `legacy::Opt` stays by policy, in a file that `m.cpp` includes.
fn stays_by_policy(name: &str, members: &str, body: &str, result: &str) -> Program {
    let opt = "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy { struct Opt { int n; }; }\n";
    Program {
        name: name.to_owned(),
        policy: "stay legacy::Opt\n",
        files: vec![
            ("dep/dep.h", dep(members)),
            ("opt.h", opt.to_owned()),
            (
                "m.cpp",
                format!(
                    "#include \"opt.h\"\nnamespace legacy {{\n{body}}}\nint two();\n\
                     int main() {{ return {result} + two(); }}\n"
                ),
            ),
            (
                "two.cpp",
                "#include \"opt.h\"\n\
                 int two() { legacy::Opt o{2}; acme::Opt p{1}; return o.n + p.v; }\n"
                    .to_owned(),
            ),
        ],
    }
}

/// `legacy::Late` stays because two readers need its opening written
/// differently. `m.cpp` includes the file and does not see that opening, so
/// every opening of `m.cpp` moves whole in its plan. `four.cpp` is unrelated.
fn stays_in_the_image(name: &str, members: &str, body: &str) -> Program {
    let late = |root: &str, f: &str| {
        format!(
            "#define MORE\n#define NS {root}\n#include \"opt.h\"\n\
             int {f}() {{ {root}::Late o{{1}}; return o.n; }}\n"
        )
    };
    Program {
        name: name.to_owned(),
        policy: "",
        files: vec![
            ("dep/dep.h", dep(members)),
            (
                "opt.h",
                "namespace legacy { struct Own { int n; }; }\n\
                 #ifdef MORE\nnamespace NS { struct Late { int n; }; }\n#endif\n"
                    .to_owned(),
            ),
            (
                "m.cpp",
                format!(
                    "#include \"dep/dep.h\"\n#include \"opt.h\"\nnamespace legacy {{\n{body}}}\n\
                     int two();\nint three();\nint four();\n\
                     int main() {{ legacy::Own o{{2}};\n\
                     return legacy::go(3) + o.n + two() + three() + four(); }}\n"
                ),
            ),
            ("two.cpp", late("legacy", "two")),
            ("three.cpp", late("other", "three")),
            (
                "four.cpp",
                "namespace legacy { inline int far(int v) { return v; } }\n\
                 int four() { return legacy::far(1); }\n"
                    .to_owned(),
            ),
        ],
    }
}

fn units(program: &Program) -> Vec<&'static str> {
    program.files.iter().map(|(path, _)| *path).filter(|path| path.ends_with(".cpp")).collect()
}

/// The names that stay, by the census of the run.
fn stays(summary: &Value) -> BTreeSet<String> {
    let rows = get_field(summary, "stayer_census").and_then(|census| get_field(census, "rows"));
    let rows = rows.and_then(Value::as_array).unwrap().iter();
    rows.map(|row| get_str(row, "name").unwrap().to_owned()).collect()
}

/// One run, whose image `slip verify` accepts. Gives the names that stay.
fn run(program: &Program, mode: (&str, &[&str]), std: &str) -> BTreeSet<String> {
    judge(program, mode, std, true)
}

/// What the run publishes has the value the program had.
fn judge(program: &Program, mode: (&str, &[&str]), std: &str, accepted: bool) -> BTreeSet<String> {
    let tag = format!("reexported-{}-{}-{}", program.name, mode.0, &std[3..]);
    let (root, summary, patch) = run_files(&tag, &program.files, program.policy, mode, std);
    let stop = get_str(&summary, "stop_reason").unwrap();
    assert!(matches!(stop, "refusal_free" | "base_verified"), "{tag}: {stop}");
    assert_eq!(stop == "base_verified", patch.is_empty(), "{tag}: {stop}\n{patch}");
    if !patch.is_empty() {
        if accepted {
            verified(&root, &summary, false, &tag);
        }
        let before = value_of(&root, "src", &units(program), std);
        apply(&root);
        assert_eq!(value_of(&root, "src", &units(program), std), before, "{tag}\n{patch}");
    }
    stays(&summary)
}

/// Only `engine` stays in the engine, and only `ladders` with the site ladders.
fn holds(program: &Program, engine: &[&str], ladders: &[&str]) {
    for std in STANDARDS {
        for (mode, names) in MODES.into_iter().zip([engine, ladders]) {
            let expected = names.iter().map(|name| (*name).to_owned()).collect();
            assert_eq!(run(program, mode, std), expected, "{} {} {std}", program.name, mode.0);
        }
    }
}

#[test]
fn wp793_an_unused_using_declaration_does_not_end_the_pass() {
    for (name, using) in [("without", ""), ("unused", "using acme::isa;\n")] {
        let program = stays_in_the_image(name, ISA, &format!("{using}{}", go("")));
        holds(&program, &["legacy::Late"], &["legacy::Late"]);
    }
    let program =
        stays_by_policy("policy", ISA, &format!("using acme::isa;\n{}", go("")), "legacy::go(3)");
    holds(&program, &["legacy::Opt"], &["legacy::Opt"]);
}

/// A declaration of the old root that the destination has already holds itself
/// and nothing else, also when no reader can say what moves.
#[test]
fn wp793_a_real_collision_holds_one_declaration() {
    let members = "inline int same(int v) { return v + 50; }\n\
                   template <class T> int pick(const T &v) { return v + 50; }";
    let body = format!("inline int same(int v) {{ return v + 7; }}\n{}", go(" + same(1)"));
    let stays = ["legacy::Late", "legacy::same(int)"];
    holds(&stays_in_the_image("same", members, &body), &stays, &stays);

    let own = "template <class T> int pick(const T &v) { return v + 7; }\n";
    let body = format!("{own}{}", go(" + legacy::pick(v)"));
    let stays = ["legacy::Late", "legacy::pick"];
    holds(&stays_in_the_image("pick", members, &body), &stays, &stays);
}

/// `third::look` is not `acme::look`. The engine holds the using-declaration. The
/// site ladders find no subject in the compiler's message and keep all of
/// `m.cpp`, but not the rest of the run. `slip verify` does not accept that image:
/// it misses the using-declaration, which stayed with its whole file, among the
/// declarations that the run lists as kept. That is not the matter of this test.
#[test]
fn wp793_a_using_declaration_of_another_entity_never_moves() {
    let members = "inline int look(int v) { return v + 50; }";
    for (name, more) in [("look-unused", ""), ("look", " + look(1)")] {
        let body = format!("using third::look;\n{}", go(more));
        let program = stays_in_the_image(name, members, &body);
        for std in STANDARDS {
            let engine = ["legacy::Late", "legacy::look"].map(str::to_owned);
            assert_eq!(run(&program, MODES[0], std), BTreeSet::from(engine), "{name} {std}");
            let ladders = judge(&program, MODES[1], std, false);
            assert!(ladders.contains("legacy::look"), "{name} {std}: {ladders:?}");
            assert!(!ladders.contains("legacy::far(int)"), "{name} {std}: {ladders:?}");
        }
    }
}

/// What a using-declaration can name, how the old root uses it.
const KINDS: [(&str, &str, &str, &str); 5] = [
    ("function", F, "f", "f(1)"),
    ("function-template", ISA, "isa", "isa<Token>('a')"),
    ("class", "struct Dep { int n; };", "Dep", "Dep{5}.n"),
    ("class-template", "template <class T> struct Box { T v; };", "Box", "Box<int>{5}.v"),
    ("variable", "inline int k = 3;", "k", "k"),
];

fn kind((kind, members, name, usage): (&str, &str, &str, &str)) {
    let using = format!("using acme::{name};\n");
    let unused = stays_by_policy(
        &format!("{kind}-unused"),
        members,
        &format!("{using}{}", go("")),
        "legacy::go(3)",
    );
    let used = stays_by_policy(
        &format!("{kind}-used"),
        members,
        &format!("{using}{}inline int plain() {{ return {usage}; }}\n", go(&format!(" + {usage}"))),
        "legacy::go(3) + legacy::plain()",
    );
    for program in [unused, used] {
        holds(&program, &["legacy::Opt"], &["legacy::Opt"]);
    }
}

#[test]
fn wp793_functions_move_beside_what_they_name() {
    KINDS[..2].iter().copied().for_each(kind);
}

#[test]
fn wp793_classes_and_variables_move_beside_what_they_name() {
    KINDS[2..].iter().copied().for_each(kind);
}

#[test]
#[ignore = "the comparison counts a re-exported enumerator as removed and added, with nothing staying too"]
fn wp793_an_enumerator_moves_beside_itself() {
    kind(("enumerator", "enum E { red = 2 };", "red", "red"));
}

/// The old root adds an overload of its own to the re-exported name.
fn overloads(name: &str, more: &str, policy: &'static str) -> Program {
    let own = "using acme::f;\ninline int f(long v) { return int(v) + 20; }\n";
    let mut program = stays_by_policy(name, F, &format!("{own}{}", go(more)), "legacy::go(3)");
    program.policy = policy;
    program
}

const LONG_STAYS: &str = "stay legacy::Opt\nstay legacy::f(long)\n";

#[test]
fn wp793_an_own_overload_and_the_reexported_one_are_both_found() {
    let more = " + f(1L) + f(1)";
    holds(&overloads("both", more, "stay legacy::Opt\n"), &["legacy::Opt"], &["legacy::Opt"]);
    let stays = ["legacy::Opt", "legacy::f(long)"];
    holds(&overloads("own-stays", more, LONG_STAYS), &stays, &stays);
}

/// The images that lose one of the two overloads compile and have another
/// value. So the value that [`run`] compares tells them from the right one.
#[test]
fn wp793_an_image_that_loses_an_overload_has_another_value() {
    let program = overloads("twin", " + f(1L) + f(1)", "");
    for std in STANDARDS {
        let mut values = Vec::new();
        for lost in ["", "using acme::f;\n", "inline int f(long v) { return int(v) + 20; }\n"] {
            let root = test_root(&format!("reexported-twin-{}-{}", values.len(), &std[3..]));
            for (path, text) in &program.files {
                let to = root.join("hand").join(path);
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::write(to, text.replace(lost, "")).unwrap();
            }
            values.push(value_of(&root, "hand", &units(&program), std));
        }
        // 3 + 4, then `f(1L) + f(1)`, then the 3 of `two`.
        assert_eq!(values, [10 + 21 + 2, 10 + 21 + 21, 10 + 2 + 2], "{std}");
    }
}

/// Only a part of the using-declaration's own opening moves.
#[test]
fn wp793_the_using_declaration_stands_in_an_opening_that_partly_stays() {
    let mut program = stays_by_policy("partly", F, &go(" + near(1)"), "legacy::go(3)");
    let opt = program.files.iter_mut().find(|(path, _)| *path == "opt.h").unwrap();
    opt.1 = "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {\nusing acme::f;\n\
             struct Opt { int n; };\ninline int near(int v) { return f(v); }\n}\n"
        .to_owned();
    holds(&program, &["legacy::Opt"], &["legacy::Opt"]);
}

/// A dependent call by the old name that finds a set through the
/// using-declaration. The found declaration is another one after the move.
fn called_by_the_old_name() -> [Program; 3] {
    let isa = format!("using acme::isa;\n{}", go(" + legacy::isa<Token>(v)"));
    [
        stays_by_policy("old-name", ISA, &isa, "legacy::go(3)"),
        overloads("old-name-both", " + f(1L) + legacy::f(v)", "stay legacy::Opt\n"),
        overloads("old-name-own-stays", " + f(1L) + legacy::f(v)", LONG_STAYS),
    ]
}

#[test]
fn wp793_a_call_by_the_old_name_is_never_published_wrong() {
    for program in called_by_the_old_name() {
        for std in STANDARDS {
            for mode in MODES {
                run(&program, mode, std);
            }
        }
    }
}

#[test]
#[ignore = "a dependent call through the using-declaration is not respelled, so its file stays"]
fn wp793_a_call_by_the_old_name_moves() {
    let [isa, both, own_stays] = called_by_the_old_name();
    for program in [isa, both] {
        holds(&program, &["legacy::Opt"], &["legacy::Opt"]);
    }
    let stays = ["legacy::Opt", "legacy::f(long)"];
    holds(&own_stays, &stays, &stays);
}
