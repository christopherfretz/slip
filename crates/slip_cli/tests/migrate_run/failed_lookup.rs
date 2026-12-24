//! What the judged engine and the site ladders publish of a class that moves
//! and is an argument of a lookup in a substitution that fails: the programs
//! of `common/failed_lookup.rs`, which has their values. `verify` asks for the
//! reason of each refusal (`verify/failed_lookup.rs`).
//!
//! Both modes publish nothing of a program that verify refuses, wrong or right.
//! No result depends on the standard. Each program runs at C++20, and one of
//! each family at C++17 and C++23 too. Programs with two `relocate` lines are
//! not here, because a run takes one pair of names.
use super::built::{gcc, with_linker};
use super::failed_lookup_programs::{self as programs, Program, VERIFIED};
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::report;
use super::wp584_compilers::{code_at, published};
use super::*;

type Mode = (&'static str, &'static [&'static str]);
const JUDGED: [Mode; 2] = [("engine", &["--judged-control"]), ("ladders", &["--site-ladders"])];
const ORDINARY: [Mode; 1] = [("ordinary", &[])];

/// Asks the engine and the ladders at C++20, and of the first program at C++17
/// and C++23 too.
fn check(family: &str, programs: &[Program]) {
    check_at("c++20", &JUDGED, family, programs);
    for standard in ["c++17", "c++23"] {
        check_at(standard, &JUDGED, family, &programs[..1]);
    }
}

/// Migrates each program in each mode. A program that verify refuses is left
/// as it is, and of the others the images have the values of the moved one.
fn check_at(standard: &str, modes: &[Mode], family: &str, programs: &[Program]) {
    for p in programs {
        for &(mode, options) in modes {
            let at = format!("failed-lookup-{family}-{}-{mode}-{standard}", p.name);
            let root = test_root(&at);
            let main = p.main.replace("HEADER", "dep/dep.h");
            let dep = [("dep/dep.h", &*p.dep)];
            let summary = run_with_standard(&root, "40", &main, "", &dep, options, standard);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            let stop = get_str(&summary, "stop_reason").unwrap();
            if p.said != VERIFIED {
                assert!(patch.is_empty(), "{at}: {patch}");
                let expected = match (mode, &*p.name) {
                    ("engine", _) => "rejected",
                    // Their friend is a second finding. The ladders then
                    // verify the unchanged program.
                    (_, "friend_of_a_template" | "complete") => "base_verified",
                    _ => "reader_not_accepted",
                };
                assert_eq!(stop, expected, "{at}");
                continue;
            }
            assert_eq!(stop, "refusal_free", "{at}");
            if mode == "engine" {
                let control = report(&summary).get("judged_control").unwrap();
                assert_eq!(get_str(control, "stop"), Some("published"), "{at}: {control:?}");
            }
            let mut compilers = vec![(oracle::oracle().link(), p.clang)];
            let gcc = gcc("the programs with a failed lookup");
            compilers.extend(gcc.map(|gcc| (with_linker(&gcc), p.gcc)));
            let image = published(&root);
            for (compiler, values) in compilers {
                let value = code_at(standard, &root, compiler, &image);
                assert_eq!(value, Some(values[1]), "{at}");
            }
        }
    }
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 9. For `plain` and
/// `destructor` Clang would go to 9 as well.
#[test]
fn a_function_declared_behind_the_use_is_not_published() {
    check("behind-the-use", &programs::declared_behind_the_use());
    check("by-the-unit", &[programs::declared_by_the_unit()]);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 9.
#[test]
fn a_function_declared_behind_the_use_is_not_published_however_it_is_declared() {
    check("ways", &programs::ways_into_the_namespace());
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 50.
#[test]
fn a_function_behind_a_failed_operand_is_not_published() {
    check("operand", &programs::behind_a_failed_operand());
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 50.
#[test]
fn an_operator_of_the_destination_beside_a_built_in_one_is_not_published() {
    check("operators", &programs::built_in_operators(false));
}

/// Every compiler would go from 7 to 50. A run stops with `fold_error` at a
/// lookup whose routes are not complete, with or without the destination in the
/// dependency, so only verify can show the row of those.
#[test]
fn a_lookup_that_many_directives_lead_to_is_not_published() {
    let mut programs = programs::many_routes();
    programs.retain(|p| p.name.starts_with("complete"));
    assert_eq!(programs.len(), 2);
    check("routes", &programs);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 50, and to 9 where
/// the class is completed behind the use.
#[test]
fn a_function_in_another_namespace_of_the_move_is_not_published() {
    check("another-namespace", &programs::another_namespace_of_the_move());
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 50 to 7, and in the
/// programs that declare the function behind the use from 9 to 7.
#[test]
fn a_function_in_the_namespace_the_class_leaves_is_not_published() {
    check("source", &programs::the_namespace_the_class_leaves());
}

/// KNOWN WRONG, a stated limit (`spec/verify.md` §4): every mode publishes
/// them. Clang 19 keeps 7. GCC 13 and GCC 14 change the value.
#[test]
fn known_wrong_gcc_looks_a_name_up_where_clang_does_not_and_it_is_published() {
    let programs = programs::known_wrong();
    check("known-wrong", &programs);
    check_at("c++20", &ORDINARY, "known-wrong", &programs);
}

/// KNOWN WRONG, a stated limit (`spec/verify.md` §4): the ordinary mode
/// publishes them, and every compiler goes from 7 to 50 (`ordinary_lookup_start`)
/// or from 50 to 7 (`source_start`). The engine and the ladders publish nothing.
/// WP-609 is to refuse both in the ordinary mode too; this test then turns.
#[test]
fn known_wrong_a_trial_with_a_side_effect_is_published_by_the_ordinary_mode_only() {
    let programs = programs::a_trial_with_a_side_effect();
    check_at("c++20", &JUDGED, "trial", &programs);
    let accepted: Vec<_> = programs.into_iter().map(|p| Program { said: VERIFIED, ..p }).collect();
    check_at("c++20", &ORDINARY, "trial", &accepted);
}

/// KNOWN WRONG, a stated limit (`spec/verify.md` §4): the ordinary mode
/// publishes them, and every compiler goes from 7 to 9. Verify refuses them
/// (`verify::failed_lookup`). WP-609 is to refuse them in this mode too.
#[test]
fn known_wrong_until_wp609_the_ordinary_mode_publishes_a_check_that_flips() {
    let programs = programs::declared_before_the_use();
    let accepted: Vec<_> = programs.into_iter().map(|p| Program { said: VERIFIED, ..p }).collect();
    check_at("c++20", &ORDINARY, "flips", &accepted);
}

/// Right images that are not published, a stated limit (`spec/verify.md` §8).
/// Every compiler keeps 7.
#[test]
fn a_right_image_is_not_published_if_a_dependency_opens_the_destination() {
    let mut programs = programs::right_images();
    let sample = [
        "empty",
        "member_template",
        "constructor_template",
        "generic_lambda",
        "argument",
        "late_empty",
        "call_empty",
        "compared_candidate",
    ];
    programs.retain(|p| sample.contains(&&*p.name));
    assert_eq!(programs.len(), sample.len());
    check("right", &programs);
}
