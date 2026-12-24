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

const MODES: [(&str, &str); 2] = [("engine", "--judged-control"), ("ladders", "--site-ladders")];

/// Migrates each program in both modes. A program that verify refuses is left
/// as it is, and of the others the images have the values of the moved one.
fn check(family: &str, programs: &[Program]) {
    for (standard, programs) in
        [("c++20", programs), ("c++17", &programs[..1]), ("c++23", &programs[..1])]
    {
        for p in programs {
            for (mode, option) in MODES {
                let at = format!("failed-lookup-{family}-{}-{mode}-{standard}", p.name);
                let root = test_root(&at);
                let main = p.main.replace("HEADER", "dep/dep.h");
                let dep = [("dep/dep.h", &*p.dep)];
                let summary = run_with_standard(&root, "40", &main, "", &dep, &[option], standard);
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

/// KNOWN WRONG, a stated limit (`spec/verify.md` §4): both modes publish them.
/// Clang 19 keeps 7. GCC 13 and GCC 14 go from 50 to 7 (`source`), from 9 to 7
/// (`source_late`), and from 7 to 9 (the others).
#[test]
fn known_wrong_gcc_looks_a_name_up_where_clang_does_not_and_it_is_published() {
    check("known-wrong", &programs::known_wrong());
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

#[test]
fn zz_forms_behind_a_failed_operand_in_the_destination_are_published() {
    check("zz-operand", &zz_known_forms::behind_a_failed_operand_in_the_destination());
}

#[test]
fn zz_forms_declared_behind_an_attempt_of_its_own_are_published() {
    check("zz-later", &zz_known_forms::declared_behind_an_attempt_of_its_own());
}

#[test]
fn zz_forms_with_an_explicit_constructor_are_published() {
    // The first program of a set runs at C++17 too, which has no `requires`.
    let programs = zz_known_forms::explicit_constructor();
    check("zz-explicit", &programs[1..]);
}
