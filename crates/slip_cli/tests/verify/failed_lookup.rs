//! What `slip verify` says of a class that moves and is an argument of a
//! lookup in a substitution that fails (`spec/digest.md` §2.5): the programs
//! of `common/failed_lookup.rs`, with their values before and after the move.
//!
//! The row of such a lookup writes a namespace from that namespace's own view.
//! So the images differ wherever a read-only file opens the destination too,
//! and verify refuses the wrong ones and the right ones alike. Refusing the
//! right ones is a stated limit, and the wrong ones must stay refused if it
//! goes. No result depends on the standard. Each program runs at C++20, and
//! one of each family at C++17 and C++23 too.

use super::failed_lookup_programs::{self as programs, BY_OUTCOME, Program, ROW, VERIFIED};
use super::{Fixture, declare, get, image, oracle, proc, run_bounded, str_at, u64_at};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::process::Command;

const MOVE: &str = "relocate legacy => :: acme\n";
const TWO_MOVES: &str = "relocate legacy => :: acme\nrelocate legacy2 => :: acme2\n";

/// Compares the value of `<dir>/<name>.cpp` with Clang, and with GCC if there
/// is one. A program whose value is no constant is run.
fn assert_value(f: &Fixture, standard: &str, dir: &str, p: &Program, clang: i32, by_gcc: i32) {
    let constant = p.main.contains("constexpr int value");
    let clang = [(oracle::oracle().link(), clang)];
    for (mut compiler, value) in clang.into_iter().chain(gcc().map(|gcc| (gcc, by_gcc))) {
        let at = format!("{standard} {dir}/{}", p.name);
        compiler.current_dir(f.path(dir)).args(["-w", &format!("-std={standard}")]);
        if constant {
            let check = format!("#include \"{}.cpp\"\nstatic_assert(value == {value});\n", p.name);
            f.write(&format!("{dir}/value.cc"), &check);
            compiler.args(["-fsyntax-only", "value.cc"]);
        } else {
            compiler.args(["-o", "program", &format!("{}.cpp", p.name)]);
        }
        let out = run_bounded(compiler);
        assert_eq!(out.code(), Some(0), "{at}: {}", out.stderr);
        if !constant {
            let ran = run_bounded(proc::built(&f.path(dir).join("program")));
            assert_eq!(ran.code(), Some(value), "{at}");
        }
    }
}

/// GCC 14, or `None` with a message that the test harness does not capture.
/// The gate has the compiler (`SLIP_REQUIRE_ALL=1`), so it fails there.
fn gcc() -> Option<Command> {
    let found = oracle::find_subject(&["g++-14", "g++"]).filter(|gcc| {
        let out = gcc.command().arg("-dumpversion").output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().split('.').next() == Some("14")
    });
    if found.is_none() {
        let gate = std::env::var_os("SLIP_REQUIRE_ALL").is_some_and(|v| v == "1");
        assert!(!gate, "no g++ 14 on PATH (SLIP_REQUIRE_ALL=1)");
        let said = "\n*** SKIPPED: the values with GCC. No g++ 14 on PATH. ***\n";
        std::io::stderr().write_all(said.as_bytes()).unwrap();
    }
    found.map(|gcc| {
        let mut gcc = gcc.command();
        // GCC looks for the linker on `PATH`.
        gcc.env("PATH", std::env::var_os("PATH").unwrap());
        gcc
    })
}

/// Writes each program and its image, in which all of `legacy` moved.
fn write(f: &Fixture, programs: &[Program], standard: &str) {
    let dir = f.path("s");
    let mut entries = Vec::new();
    for Program { name, dep, main, .. } in programs {
        f.both(&format!("dep/{name}.h"), dep);
        let main = main.replace("HEADER", &format!("dep/{name}.h"));
        f.write(&format!("s/{name}.cpp"), &main);
        f.write(&format!("post/{name}.cpp"), &main.replace("legacy", "acme"));
        entries.push(format!(
            "{{\"directory\": \"{}\", \"file\": \"{name}.cpp\", \
             \"command\": \"clang++ -std={standard} -c {name}.cpp\"}}",
            dir.display()
        ));
    }
    f.write("cdb.json", &format!("[\n{}\n]\n", entries.join(",\n")));
}

/// What `slip verify` says of each program of one plan: `verified`,
/// `by outcome`, or its reasons with the number of keys.
fn verdicts(f: &Fixture, programs: &[Program], rule: &str, options: &[&str]) -> Vec<String> {
    f.write("rule.txt", rule);
    let plan = f.parse_with(&[&["--owned", "s", "--readonly", "s/dep"][..], options].concat());
    let mut paths = Vec::new();
    let mut args = image(f, &mut paths);
    let mut declaration = args.clone();
    declaration.extend(["--owned", "s", "--readonly", "s/dep"]);
    let declared = declare(f, &plan, "rule.txt", &declaration);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl", "--findings", "1000"]);
    let (_, report) = f.verify_report(&plan, &args);
    assert_eq!(u64_at(get(&report, "observers"), "failed"), 0, "{report:?}");

    let list = |v: &super::Value, field: &str| {
        v.get(field).and_then(|v| v.as_array().map(<[_]>::to_vec)).unwrap_or_default()
    };
    let main = |v: &super::Value| str_at(v, "main").rsplit('/').next().unwrap().to_owned();
    let mut said = BTreeMap::new();
    for reader in list(&report, "not_verified") {
        let mut why: Vec<_> = list(&reader, "not_waived")
            .iter()
            .map(|r| format!("{} {}", str_at(r, "cause"), u64_at(r, "keys")))
            .collect();
        why.sort();
        said.insert(main(&reader), why.join(", "));
    }
    for reader in list(&report, "verified_by_outcome") {
        said.insert(main(&reader), BY_OUTCOME.to_owned());
    }
    let verdict = |p: &Program| said.get(&format!("{}.cpp", p.name)).cloned();
    programs.iter().map(|p| verdict(p).unwrap_or_else(|| VERIFIED.to_owned())).collect()
}

/// Checks what verify says of the programs at C++20, and their values.
fn check(name: &str, programs: &[Program], rule: &str) {
    check_at("c++20", name, programs, rule);
}

fn check_at(standard: &str, name: &str, programs: &[Program], rule: &str) {
    check_with(&[], standard, name, programs, rule);
}

fn check_with(options: &[&str], standard: &str, name: &str, programs: &[Program], rule: &str) {
    // `slip declare` reads at most 64 units.
    assert!(programs.len() <= 64);
    let f = Fixture::new(&format!("failed-lookup-{name}-{standard}"));
    write(&f, programs, standard);
    let verdicts = verdicts(&f, programs, rule, options);
    let said: Vec<_> = programs.iter().zip(&verdicts).map(|(p, v)| (&*p.name, &**v)).collect();
    let expected: Vec<_> = programs.iter().map(|p| (&*p.name, p.said)).collect();
    assert_eq!(said, expected, "{name}, {standard}");
    for p in programs {
        assert_value(&f, standard, "s", p, p.clang[0], p.gcc[0]);
        assert_value(&f, standard, "post", p, p.clang[1], p.gcc[1]);
    }
}

/// The programs of `family` with these names, which then name the family too.
fn sample(family: &str, programs: Vec<Program>, names: &[&str]) -> Vec<Program> {
    let chosen = programs.into_iter().filter(|p| names.contains(&&*p.name));
    let sample: Vec<_> =
        chosen.map(|p| Program { name: format!("{family}_{}", p.name), ..p }).collect();
    assert_eq!(sample.len(), names.len());
    sample
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 go from 7 to 9. The two programs that
/// call an ordinary function or a destructor go to 9 with Clang as well.
#[test]
fn a_function_declared_behind_the_use_is_refused_however_the_check_is_used() {
    check("behind-the-use", &programs::declared_behind_the_use(), MOVE);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 go from 7 to 9.
#[test]
fn a_function_the_unit_declares_behind_the_use_is_refused() {
    let program = programs::declared_by_the_unit();
    check("by-the-unit", std::slice::from_ref(&program), &format!("{MOVE}enumerate\n"));
    // A declaration that the rule does not cover is refused by itself.
    let program = Program { said: "added 1, removed 2", ..program };
    check("by-the-unit-alone", &[program], MOVE);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 go from 7 to 9.
#[test]
fn a_function_declared_behind_the_use_is_refused_however_it_is_declared() {
    check("ways", &programs::ways_into_the_namespace(), MOVE);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 go from 7 to 50.
#[test]
fn a_function_behind_a_failed_operand_is_refused() {
    check("operand", &programs::behind_a_failed_operand(), MOVE);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 go from 7 to 50.
#[test]
fn an_operator_of_the_destination_beside_a_built_in_one_is_refused() {
    check("operators", &programs::built_in_operators(false), MOVE);
}

/// Every compiler goes from 7 to 50, and with an empty destination none
/// changes. GCC 13 does not link the `order` programs.
#[test]
fn a_lookup_that_many_directives_lead_to_is_refused() {
    check("routes", &programs::many_routes(), MOVE);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 go from 7 to 50, and to 9 where the
/// class is completed behind the use.
#[test]
fn a_function_in_another_namespace_of_the_move_is_refused() {
    check("another-namespace", &programs::another_namespace_of_the_move(), MOVE);
}

/// Two `relocate` lines. Clang 19 keeps 7. GCC 13 and GCC 14 go from 7 to 50,
/// and to 9 where the class is completed behind the use.
///
/// KNOWN WRONG, a stated limit (`spec/verify.md` §4): `second_opened` is
/// verified, and GCC goes from 7 to 50. The dependency opens only the
/// destination of the second line, and the row that names that one is never
/// written: the front end stops at the operand before it.
#[test]
fn a_function_in_the_destination_of_a_second_line_is_refused_only_beside_the_first() {
    let programs = programs::second_destination();
    check("second-line", &programs, TWO_MOVES);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 go from 50 to 7, and in the programs
/// that declare the function behind the use from 9 to 7.
#[test]
fn a_function_in_the_namespace_the_class_leaves_is_refused_beside_the_destination() {
    check("source", &programs::the_namespace_the_class_leaves(), MOVE);
}

/// KNOWN WRONG, a stated limit (`spec/verify.md` §4). Clang 19 keeps 7. GCC 13
/// and GCC 14 change the value. In `ordinary_lookup` the set that ordinary
/// lookup found differs in a pattern of the class that moves, and no selection
/// of the run shows which function is taken. The closed world waives that
/// (§9.3), so the reader is accepted by its outcome.
#[test]
fn known_wrong_gcc_looks_a_name_up_where_clang_does_not() {
    known_wrong("known-wrong", &[], BY_OUTCOME);
}

/// The open world only notes that pattern.
#[test]
fn known_wrong_gcc_looks_a_name_up_where_clang_does_not_open_world() {
    known_wrong("known-wrong-open", &["--open-world"], VERIFIED);
}

/// Every program at C++20, and `ordinary_lookup` at C++17 and C++23 too.
fn known_wrong(name: &str, options: &[&str], ordinary_lookup: &'static str) {
    let mut programs = programs::known_wrong();
    let row = programs.iter_mut().find(|p| p.name == "ordinary_lookup").unwrap();
    row.said = ordinary_lookup;
    let row = [row.clone()];
    check_with(options, "c++20", name, &programs, MOVE);
    for standard in ["c++17", "c++23"] {
        check_with(options, standard, name, &row, MOVE);
    }
}

/// Wrong images with every compiler. No mode publishes them
/// (`migrate_run::failed_lookup`).
#[test]
fn an_image_that_every_compiler_changes_is_refused() {
    let mut programs = programs::a_trial_with_a_side_effect();
    programs.extend(programs::declared_before_the_use());
    check("every-compiler", &programs, MOVE);
}

/// A program that has another value with GCC than with Clang before any move
/// (`spec/verify.md` §4), and a move that makes one: verify refuses that.
#[test]
fn a_constant_that_asks_for_a_later_definition_has_two_values() {
    check("two-values", &programs::two_values_of_a_constant(), MOVE);
}

/// A stated limit (`spec/verify.md` §8). Every compiler keeps 7.
#[test]
fn a_right_image_is_refused_if_a_dependency_opens_the_destination() {
    check("right", &programs::right_images(), MOVE);
}

/// A stated limit (`spec/verify.md` §8). Every compiler keeps 7.
#[test]
fn a_built_in_operator_beside_an_empty_destination_is_refused() {
    check("operators-empty", &programs::built_in_operators(true), MOVE);
}

/// The refusals above come from the row: without what opens the destination,
/// verify accepts the same program. It still refuses a constraint that names
/// something undeclared (`UNRESOLVED`), so those programs show nothing of the
/// row. Where the class leaves a namespace with the function, GCC's value
/// changes all the same (`known_wrong_gcc_looks_a_name_up_where_clang_does_not`).
#[test]
fn the_same_programs_are_accepted_if_nothing_else_opens_the_destination() {
    let programs: Vec<_> = [
        sample("use", programs::declared_behind_the_use(), &["function", "destructor"]),
        sample("way", programs::ways_into_the_namespace(), &["friend_of_a_template"]),
        sample(
            "operand",
            programs::behind_a_failed_operand(),
            &["sum", "argument", "argument_after_alias", "concept"],
        ),
        sample("operator", programs::built_in_operators(false), &["comparisons", "plain"]),
        sample("routes", programs::many_routes(), &["incomplete", "incomplete_order"]),
        sample(
            "another",
            programs::another_namespace_of_the_move(),
            &["nested_type", "member_argument", "completed_base"],
        ),
        sample("source", programs::the_namespace_the_class_leaves(), &["sum", "late"]),
        sample(
            "right",
            programs::right_images(),
            &["empty", "member_template", "another_namespace", "call_empty"],
        ),
    ]
    .iter()
    .flatten()
    .map(Program::alone)
    .collect();
    assert!(programs.iter().all(|p| p.said != ROW));
    check("alone", &programs, MOVE);
}

#[test]
fn one_program_of_each_family_ends_the_same_at_the_other_standards() {
    let programs = [
        sample("use", programs::declared_behind_the_use(), &["function"]),
        sample("way", programs::ways_into_the_namespace(), &["template"]),
        sample("operand", programs::behind_a_failed_operand(), &["sum"]),
        sample("operator", programs::built_in_operators(false), &["comparisons"]),
        sample("empty_operator", programs::built_in_operators(true), &["comparisons"]),
        sample("routes", programs::many_routes(), &["incomplete_order"]),
        sample("another", programs::another_namespace_of_the_move(), &["nested_type"]),
        sample("second", programs::second_destination(), &["both_opened", "second_opened"]),
        sample("source", programs::the_namespace_the_class_leaves(), &["sum"]),
        sample("known", programs::known_wrong(), &["source", "deduction"]),
        sample("right", programs::right_images(), &["empty"]),
    ]
    .concat();
    for standard in ["c++17", "c++23"] {
        check_at(standard, "families", &programs, TWO_MOVES);
    }
}
