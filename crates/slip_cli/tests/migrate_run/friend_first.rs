//! A friend line declares a name that nothing before it declares. The name
//! belongs to the old namespace, and the line cannot write another one, so the
//! name and the class that writes the line stay or move together. Before, only
//! a later line for the name was tied to its class: the plan moved the name
//! out of the text of a class that stayed, and no file that read that text was
//! edited.
//!
//! Each program runs in the engine, with the site ladders and in ordinary
//! mode, at C++17, C++20 and C++23. The three modes write the same patch. The
//! program returns 7 before and after it with clang++, g++ 13 and g++.

use std::collections::BTreeSet;

use super::wp438_judge::run_with_standard;
use super::wp631_friend::exit;
use super::*;

const MODES: [(&str, &[&str]); 3] = [
    ("engine", &["--closed-world", "--judged-control", "--judge-rounds", "10"]),
    ("ladders", &["--closed-world", "--site-ladders"]),
    ("ordinary", &["--closed-world"]),
];
const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

struct Program {
    name: &'static str,
    files: Vec<(&'static str, String)>,
    policy: &'static str,
    /// The units that stay, in order, without those that a read-only file
    /// declares. Every other one moves.
    stays: &'static [&'static str],
}

/// A class with a value, and `line` in its text.
fn class(name: &str, line: &str, value: u32) -> String {
    format!("class {name} {{ {line} int v = {value}; public: int get() const {{ return v; }} }};\n")
}

fn header(body: &str) -> String {
    format!("#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {{\n{body}}}\n")
}

/// The read-only header names the class `name` of the old namespace, so that
/// class stays.
fn holds(name: &str) -> String {
    format!("#pragma once\nnamespace legacy {{ class {name}; }}\n")
}

/// Moves in every program.
const FREE: &str = "class Free { public: int n = 1; };\n";

fn main_of(includes: &[&str], sum: &str) -> String {
    format!("#include \"{}\"\nint main() {{ return {sum}; }}\n", includes.join("\"\n#include \""))
}

fn program(
    name: &'static str,
    files: Vec<(&'static str, String)>,
    policy: &'static str,
    stays: &'static [&'static str],
) -> Program {
    Program { name, files, policy, stays }
}

fn programs() -> Vec<Program> {
    let mut programs = classes_that_name_it();
    programs.extend(classes_that_part());
    programs.extend(functions());
    programs.extend(defined_elsewhere());
    programs
}

/// The sum of the programs with two classes that write the line.
const SUM: &str = "legacy::P().get() + legacy::Q().get() + legacy::Free().n";

fn p_and_q() -> (String, String) {
    (class("P", "friend class G;", 2), class("Q", "friend class G;", 4))
}

fn classes_that_name_it() -> Vec<Program> {
    let (p, q) = p_and_q();
    vec![
        // LLVM's `PtrToIntOperator`: one friend is declared nowhere else, and
        // the other one holds the class.
        program(
            "a_friend_holds_the_class",
            vec![
                ("dep/dep.h", holds("K")),
                (
                    "op.h",
                    header(&format!(
                        "class K;\n{FREE}{}\
                         class K {{ public: static int read(const P &p) {{ return p.v; }} }};\n",
                        class("P", "friend class G; friend class K;", 3)
                    )),
                ),
                (
                    "m.cpp",
                    main_of(
                        &["op.h"],
                        "legacy::P().get() + legacy::K::read(legacy::P()) + legacy::Free().n",
                    ),
                ),
            ],
            "",
            &["G", "P"],
        ),
        program(
            "two_classes_that_move",
            vec![
                ("dep/dep.h", String::new()),
                ("op.h", header(&format!("{FREE}{p}{q}"))),
                ("m.cpp", main_of(&["op.h"], SUM)),
            ],
            "",
            &[],
        ),
    ]
}

/// One of the two classes stays. Its line is the first one, or not.
fn classes_that_part() -> Vec<Program> {
    let (p, q) = p_and_q();
    vec![
        program(
            "the_second_line_stays",
            vec![
                ("dep/dep.h", holds("Q")),
                ("op.h", header(&format!("{FREE}{p}{q}"))),
                ("m.cpp", main_of(&["op.h"], SUM)),
            ],
            "",
            &["G", "P"],
        ),
        program(
            "the_first_line_stays",
            vec![
                ("dep/dep.h", holds("Q")),
                ("op.h", header(&format!("{FREE}{q}{p}"))),
                ("m.cpp", main_of(&["op.h"], SUM)),
            ],
            "",
            &["G", "P"],
        ),
        program(
            "two_headers",
            vec![
                ("dep/dep.h", holds("Q")),
                ("op.h", header(&format!("{FREE}{p}"))),
                ("q.h", header(&q)),
                ("m.cpp", main_of(&["q.h", "op.h"], SUM)),
            ],
            "",
            &["G", "P"],
        ),
        // The other class is in the read-only header, which also opens the
        // destination. The owned line is the first one.
        program(
            "a_read_only_class",
            vec![
                (
                    "dep/dep.h",
                    format!(
                        "#pragma once\nnamespace legacy {{\n{q}}}\n\
                         namespace acme {{ class Other; }}\n"
                    ),
                ),
                ("op.h", format!("#pragma once\nnamespace legacy {{\n{FREE}{p}}}\n")),
                ("m.cpp", main_of(&["op.h", "dep/dep.h"], SUM)),
            ],
            "",
            &["G", "P"],
        ),
    ]
}

/// Only argument lookup finds `touch`. One class declares it and another one
/// defines it, and either one can stay.
fn functions() -> Vec<Program> {
    let touch = "struct A { int v = 6; friend int touch(A &); };\n\
                 class B { friend int touch(A &a) { return a.v; } };\n";
    let adl =
        "#include \"op.h\"\nint main() { legacy::A a; return touch(a) + legacy::Free().n; }\n";
    vec![
        program(
            "a_function_whose_definition_stays",
            vec![
                ("dep/dep.h", holds("B")),
                ("op.h", header(&format!("{FREE}{touch}"))),
                ("m.cpp", adl.to_owned()),
            ],
            "",
            &["A", "touch"],
        ),
        program(
            "a_function_whose_argument_stays",
            vec![
                ("dep/dep.h", "#pragma once\nnamespace legacy { struct A; }\n".to_owned()),
                ("op.h", header(&format!("{FREE}{touch}"))),
                ("m.cpp", adl.to_owned()),
            ],
            "",
            &["B", "touch"],
        ),
        program(
            "a_function_that_moves",
            vec![
                ("dep/dep.h", String::new()),
                ("op.h", header(&format!("{FREE}{touch}"))),
                ("m.cpp", adl.to_owned()),
            ],
            "",
            &[],
        ),
    ]
}

/// `G` is an ordinary class of another file, and no command reads both files.
/// The two still stay or move together, whichever of them has a reason.
fn defined_elsewhere() -> Vec<Program> {
    let (p, _) = p_and_q();
    let g = class("G", "", 4);
    let apart = "#include \"op.h\"\nint q();\n\
                 int main() { return legacy::P().get() + q() + legacy::Free().n; }\n";
    let other = |h: &str| format!("#include \"{h}\"\nint q() {{ return legacy::G().get(); }}\n");
    vec![
        program(
            "defined_in_a_read_only_file",
            vec![
                ("dep/dep.h", format!("#pragma once\nnamespace legacy {{\n{g}}}\n")),
                ("op.h", format!("#pragma once\nnamespace legacy {{\n{FREE}{p}}}\n")),
                ("m.cpp", apart.to_owned()),
                ("q.cpp", other("dep/dep.h")),
            ],
            "",
            &["P"],
        ),
        program(
            "defined_in_another_file_that_stays",
            vec![
                ("dep/dep.h", String::new()),
                ("op.h", header(&format!("{FREE}{p}"))),
                ("g.h", header(&g)),
                ("m.cpp", apart.to_owned()),
                ("q.cpp", other("g.h")),
            ],
            "stay legacy::G\n",
            &["G", "P"],
        ),
        program(
            "defined_in_another_file_beside_a_class_that_stays",
            vec![
                ("dep/dep.h", String::new()),
                ("op.h", header(&format!("{FREE}{p}"))),
                ("g.h", header(&g)),
                ("m.cpp", apart.to_owned()),
                ("q.cpp", other("g.h")),
            ],
            "stay legacy::P\n",
            &["G", "P"],
        ),
        program(
            "defined_in_another_file",
            vec![
                ("dep/dep.h", String::new()),
                ("op.h", header(&format!("{FREE}{p}"))),
                ("g.h", header(&g)),
                ("m.cpp", apart.to_owned()),
                ("q.cpp", other("g.h")),
            ],
            "",
            &[],
        ),
    ]
}

fn migrate(root: &Path, program: &Program, options: &[&str], std: &str) -> (Value, String) {
    let main = program.files.iter().find(|(path, _)| *path == "m.cpp").unwrap();
    let files: Vec<_> = program
        .files
        .iter()
        .filter(|(path, _)| *path != "m.cpp")
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let summary = run_with_standard(root, "", &main.1, program.policy, &files, options, std);
    (summary, fs::read_to_string(root.join("final.patch")).unwrap())
}

/// The units of the last plan that stay for another reason than a read-only
/// declaration (S1), without the namespace and the parameters of a function.
fn stayers(root: &Path) -> Vec<String> {
    let plans = (1..).map(|n| root.join(format!("store/stay-explain.{n}")));
    let last = plans.take_while(|path| path.exists()).last().unwrap();
    let mut names = BTreeSet::new();
    for line in fs::read_to_string(last).unwrap().lines() {
        let mut fields = line.split('\t');
        if let (Some(rule), _, Some(name)) = (fields.next(), fields.next(), fields.next())
            && !matches!(rule, "S1" | "-")
        {
            let name = name.trim_start_matches("legacy::").split('(').next().unwrap();
            names.insert(name.to_owned());
        }
    }
    names.into_iter().collect()
}

/// The exit of the program with each compiler. They have to agree.
fn value(root: &Path, program: &Program, std: &str) -> i32 {
    let is_unit = |path: &&str| Path::new(path).extension().is_some_and(|ext| ext == "cpp");
    let units: Vec<_> = program.files.iter().map(|(path, _)| *path).filter(is_unit).collect();
    let mut compilers = vec![oracle::oracle().link(), proc::program("g++")];
    compilers.extend(oracle::find_subject(&["g++-13"]).map(|gcc| gcc.command()));
    let exits: BTreeSet<_> =
        compilers.into_iter().map(|compiler| exit(root, "src", &units, compiler, std)).collect();
    assert_eq!(exits.len(), 1, "{} {std}: {exits:?}", program.name);
    *exits.first().unwrap()
}

fn apply(root: &Path) {
    let mut patch = proc::tool("patch");
    patch.args(["-s", "-p0", "-d"]).arg(root.join("src"));
    assert!(patch.arg("-i").arg(root.join("final.patch")).status().unwrap().success());
}

#[test]
fn friend_first_the_name_goes_with_the_class_that_writes_it() {
    for program in programs() {
        for std in STANDARDS {
            let mut published = BTreeSet::new();
            for (mode, options) in MODES {
                let tag = format!("{} {mode} {std}", program.name);
                let root = test_root(&format!("friend-first-{}", tag.replace(' ', "-")));
                let (summary, patch) = migrate(&root, &program, options, std);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                assert_eq!(stayers(&root), program.stays, "{tag}: {summary:?}");
                assert!(patch.contains("+namespace acme {"), "{tag}\n{patch}");
                // The modes write the same image, so its value is taken once.
                if published.insert(patch) {
                    let before = value(&root, &program, std);
                    apply(&root);
                    assert_eq!((before, value(&root, &program, std)), (7, 7), "{tag}");
                }
            }
            assert_eq!(published.len(), 1, "{} {std}: {published:?}", program.name);
        }
    }
}

/// The run does not know every reader of the tree. A line is a tie all the
/// same: whatever a reader that is not here declares, the text of the class
/// that stays declares the name too.
#[test]
fn friend_first_an_open_world_plans_the_same() {
    let program = &programs()[0];
    for std in STANDARDS {
        for (mode, options) in MODES {
            let root = test_root(&format!("friend-first-closed-{mode}-{}", &std[3..]));
            let (closed, patch) = migrate(&root, program, options, std);
            let root = test_root(&format!("friend-first-open-{mode}-{}", &std[3..]));
            let options = [&["--open-world"][..], &options[1..]].concat();
            let (open, open_patch) = migrate(&root, program, &options, std);
            for (summary, value) in [(&closed, true), (&open, false)] {
                let said = get_field(summary, "closed_world");
                assert_eq!(said, Some(&Value::Bool(value)), "{mode} {std}");
            }
            assert_eq!(stayers(&root), program.stays, "{mode} {std}");
            assert!(
                !patch.is_empty() && patch == open_patch,
                "{mode} {std}\n{patch}\n{open_patch}"
            );
        }
    }
}

/// The destination has a class of the name already. If the class that writes
/// the line moves, its line befriends that one, and 1 becomes 50. The judge
/// refuses this: the engine publishes nothing, and the other modes hold the
/// class back. If the class stays for another reason, its line and the name
/// stay with it, and every mode publishes the rest.
#[test]
fn friend_first_the_destination_has_the_name() {
    let destination = "namespace acme { class G { public:
  template <class T> static auto see(int) -> decltype((void)T().v, 0) { return 50; }
  template <class T> static int see(...) { return 1; } }; }
";
    let sum = "legacy::P().get() + legacy::Free().n + acme::G::see<legacy::P>(0)";
    let body = format!("{FREE}{}", class("P", "friend class G;", 5));
    for (name, held) in [("moves", ""), ("stays", "namespace legacy { class P; }\n")] {
        let program = Program {
            name,
            files: vec![
                ("dep/dep.h", format!("#pragma once\n{held}{destination}")),
                ("op.h", header(&body)),
                ("m.cpp", main_of(&["op.h"], sum)),
            ],
            policy: "",
            stays: if held.is_empty() { &["G", "P"] } else { &["G"] },
        };
        for std in STANDARDS {
            for (mode, options) in MODES {
                let tag = format!("{name} {mode} {std}");
                let root = test_root(&format!("friend-first-twin-{}", tag.replace(' ', "-")));
                let (summary, patch) = migrate(&root, &program, options, std);
                if held.is_empty() && mode == "engine" {
                    assert_eq!(get_str(&summary, "stop_reason"), Some("rejected"), "{tag}");
                    assert_eq!(patch, "", "{tag}");
                    continue;
                }
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                assert_eq!(stayers(&root), program.stays, "{tag}: {summary:?}");
                assert!(patch.contains("+namespace acme {"), "{tag}\n{patch}");
                let before = value(&root, &program, std);
                apply(&root);
                assert_eq!((before, value(&root, &program, std)), (7, 7), "{tag}\n{patch}");
            }
        }
    }
    // What the refused image would do, written by hand.
    let hand = Program {
        name: "hand",
        files: vec![
            ("dep/dep.h", format!("#pragma once\n{destination}")),
            ("op.h", header(&body).replace("namespace legacy", "namespace acme")),
            ("m.cpp", main_of(&["op.h"], &sum.replace("legacy::", "acme::"))),
        ],
        policy: "",
        stays: &[],
    };
    for std in STANDARDS {
        let root = test_root(&format!("friend-first-twin-hand-{}", &std[3..]));
        for (path, text) in &hand.files {
            let path = root.join("src").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        assert_eq!(value(&root, &hand, std), 56, "{std}");
    }
}
