//! What the judged engine and the site ladders publish of a class that moves
//! and is an argument of a lookup in a substitution that fails: the programs
//! of `common/failed_lookup.rs`, which has their values. `verify` asks for the
//! reason of each refusal (`verify/failed_lookup.rs`).
//!
//! With `--records-only` both modes publish nothing of a program that verify refuses,
//! wrong or right. Without it the compiler of the reader's own command decides
//! (`unrelated_function`, and `closed_world_limits.rs`).
//! The one pass is asked of the programs with a failed operand.
//! No result depends on the standard. Each program runs at C++20, and one of
//! each family at C++17 and C++23 too. Programs with two `relocate` lines are
//! not here, because a run takes one pair of names.
use super::built::{gcc, with_linker};
use super::failed_lookup_programs::{
    self as programs, BY_OUTCOME, Program, ROW, UNRESOLVED, VERIFIED,
};
use super::lost_calls::{one_pass_changes_the_value_with_gcc, one_pass_refuses};
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::report;
use super::wp584_compilers::{code_at, published};
use super::wp636_stays::lost;
use super::*;

type Mode = (&'static str, &'static [&'static str]);
const MODES: [Mode; 2] = [
    ("engine", &["--judged-control", "--records-only"]),
    ("ladders", &["--site-ladders", "--records-only"]),
];

/// Asks the engine and the ladders at C++20, and of the first program at C++17
/// and C++23 too.
fn check(family: &str, programs: &[Program]) {
    check_at("c++20", family, programs);
    for standard in ["c++17", "c++23"] {
        check_at(standard, family, &programs[..1]);
    }
}

/// Migrates each program in each mode. A program that verify refuses is left
/// as it is, and of the others the images have the values of the moved one.
fn check_at(standard: &str, family: &str, programs: &[Program]) {
    for p in programs {
        for (mode, options) in MODES {
            let at = format!("failed-lookup-{family}-{}-{mode}-{standard}", p.name);
            let root = test_root(&at);
            let main = p.main.replace("HEADER", "dep/dep.h");
            let dep = [("dep/dep.h", &*p.dep)];
            let summary = run_with_standard(&root, "40", &main, "", &dep, options, standard);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            let stop = get_str(&summary, "stop_reason").unwrap();
            if ![VERIFIED, BY_OUTCOME].contains(&p.said) {
                assert!(patch.is_empty(), "{at}: {patch}");
                let expected = match (mode, p.said) {
                    // Every mover stays, and the unchanged program is verified.
                    ("engine", _) => "base_verified",
                    // No finding decides, so the gate does not reject it.
                    (_, UNRESOLVED) => "reader_not_accepted",
                    // The gate rejects the image. The run then verifies the
                    // unchanged program.
                    _ => "base_verified",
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
    let _back_out = back_out::back_out();
    check("behind-the-use", &programs::declared_behind_the_use());
    check("by-the-unit", &[programs::declared_by_the_unit()]);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 9.
#[test]
fn a_function_declared_behind_the_use_is_not_published_however_it_is_declared() {
    let _back_out = back_out::back_out();
    check("ways", &programs::ways_into_the_namespace());
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 50. The one pass
/// publishes the two with a constraint, which the next test has, and no other.
#[test]
fn a_function_behind_a_failed_operand_is_not_published() {
    let mut programs = programs::behind_a_failed_operand();
    let back_out = back_out::back_out();
    check("operand", &programs);
    drop(back_out);
    programs.retain(|p| p.said != UNRESOLVED);
    assert_eq!(programs.len(), 14);
    let others = ["c++17", "c++23"].map(|standard| (standard, &programs[0]));
    for (standard, p) in programs.iter().map(|p| ("c++20", p)).chain(others) {
        let at = format!("failed-lookup-operand-{}-one-pass-{standard}", p.name);
        let main = p.main.replace("HEADER", "dep/dep.h");
        let causes = one_pass_refuses(&at, standard, &main, ("dep/dep.h", &p.dep));
        let kind = if p.said == ROW { "DerivedChanged" } else { "DerivedIndeterminate" };
        let [cause] = &causes[..] else { panic!("{at}: {causes:?}") };
        assert!(cause.starts_with(&format!("{kind} dep/dep.h:")), "{at}: {cause}");
    }
}

/// A stated limit of the one pass (`spec/landed/migrate/WP-1018.md` §3). An operand
/// of the constraint names something undeclared, and `hit` is behind it. GCC looks
/// `hit` up all the same and finds the destination's: 7 before and 50 after. Clang
/// 19, and so the front end, does not, and gives 7 for both.
#[test]
fn limit_other_compiler_a_function_behind_a_failed_operand_of_a_constraint_is_published() {
    let mut programs = programs::behind_a_failed_operand();
    programs.retain(|p| p.said == UNRESOLVED);
    let names: Vec<_> = programs.iter().map(|p| &*p.name).collect();
    assert_eq!(names, ["requires_clause", "concept"]);
    for p in &programs {
        let tag = format!("failed-lookup-limit-{}", p.name);
        let main = p.main.replace("HEADER", "dep/dep.h");
        one_pass_changes_the_value_with_gcc(&tag, &p.dep, &main, None);
    }
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 50.
#[test]
fn an_operator_of_the_destination_beside_a_built_in_one_is_not_published() {
    let _back_out = back_out::back_out();
    check("operators", &programs::built_in_operators(false));
}

/// Every compiler would go from 7 to 50. A run stops with `fold_error` at a
/// lookup whose routes are not complete, with or without the destination in the
/// dependency, so only verify can show the row of those.
#[test]
fn a_lookup_that_many_directives_lead_to_is_not_published() {
    let _back_out = back_out::back_out();
    let mut programs = programs::many_routes();
    programs.retain(|p| p.name.starts_with("complete"));
    assert_eq!(programs.len(), 2);
    check("routes", &programs);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 50, and to 9 where
/// the class is completed behind the use.
#[test]
fn a_function_in_another_namespace_of_the_move_is_not_published() {
    let _back_out = back_out::back_out();
    check("another-namespace", &programs::another_namespace_of_the_move());
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 50 to 7, and in the
/// programs that declare the function behind the use from 9 to 7.
#[test]
fn a_function_in_the_namespace_the_class_leaves_is_not_published() {
    let _back_out = back_out::back_out();
    check("source", &programs::the_namespace_the_class_leaves());
}

/// KNOWN WRONG, a stated limit (`spec/verify.md` §4): both modes publish
/// 8 of the 17 WRONG images, 4 of them accepted by outcome only. Clang 19 keeps
/// 7. GCC 13 and GCC 14 change the value.
///
/// The other 9 are not published since Kiln WP-5745: an operand behind the one
/// that failed has no account any more. That refuses right images too
/// (`wp907_known_loss_an_unrelated_function_in_the_destination`).
#[test]
fn known_wrong_gcc_looks_a_name_up_where_clang_does_not_and_it_is_published() {
    let _back_out = back_out::back_out();
    let (held, programs): (Vec<_>, Vec<_>) =
        programs::known_wrong().into_iter().partition(|p| HELD.contains(&&*p.name));
    assert_eq!((held.len(), programs.len()), (9, 8));
    check("known-wrong", &programs);
    check_at("c++20", "known-wrong", &held);
}

/// The programs of [`programs::known_wrong`] that verify refuses since Kiln WP-5745.
const HELD: [&str; 9] = [
    "later_class",
    "later_alias",
    "alias",
    "alias_and_call",
    "class_default",
    "return_type",
    "array_bound",
    "template_default",
    "noexcept",
];

/// The right twin of the program `name` of [`programs::known_wrong`]. A read-only
/// header already opens the destination, and declares a function there that the
/// lookup does not ask for. Every compiler returns 7 for the program, and for the
/// image that was published until Kiln WP-5745. An operand behind the failed one
/// has no account since then, so the row of the alias, or of the match of `Y`, is
/// compared with the namespace in it, and differs. By the records no mode publishes
/// anything, with or without `--judge-rounds`. The front end's certificate would
/// bring the images back.
///
/// `compared` gets each run of the engine in which the compiled code decides about
/// the row (WP-799).
fn unrelated_function(name: &str, compared: impl Fn(&str, &Path, &str, &Value)) {
    let [engine, ladders] = MODES;
    let runs = [(engine, ""), (engine, "40"), (ladders, ""), (ladders, "40")];
    let mut p = programs::known_wrong().into_iter().find(|p| p.name == name).unwrap();
    let line =
        |l: &str| if l.contains("acme") { l.replace("int hit(", "int hat(") } else { l.into() };
    p.dep = p.dep.lines().map(line).collect::<Vec<_>>().join("\n") + "\n";
    assert!(p.dep.contains("int hat("), "{}", p.dep);
    let main = p.main.replace("HEADER", "dep/dep.h");
    for standard in ["c++17", "c++20", "c++23"] {
        let run = |mode: &str, options: &[&str], rounds: &str| {
            let at = format!("failed-lookup-unrelated-{name}-{mode}{rounds}-{standard}");
            let root = test_root(&at);
            let dep = [("dep/dep.h", &*p.dep)];
            let summary = run_with_standard(&root, rounds, &main, "", &dep, options, standard);
            (at, root, summary)
        };
        for ((mode, options), rounds) in runs {
            let (at, root, summary) = run(mode, options, rounds);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert_eq!(lost(&at, &summary, &patch), ["finding: DerivedChanged"], "{at}");
        }
        let (at, root, summary) = run("compared", &["--judged-control"], "40");
        compared(&at, &root, standard, &summary);
    }
}

#[test]
fn wp802_an_unrelated_function_and_a_later_class_are_published() {
    let _back_out = back_out::back_out();
    unrelated_function("later_class", |at, root, standard, summary| {
        assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{at}");
        let image = published(root);
        let gcc = gcc("a right image beside an unrelated function").map(|gcc| with_linker(&gcc));
        for compiler in [oracle::oracle().link()].into_iter().chain(gcc) {
            assert_eq!(code_at(standard, root, compiler, &image), Some(7), "{at}");
        }
    });
}

/// The code of this program has no moved name, and the row that differs is a
/// `derived_changed` one: it may stand for another choice in an instantiation, so
/// the reader stays refused though its code is equal (WP-907 §1 rule 1).
#[test]
fn wp907_known_loss_an_unrelated_function_in_the_destination() {
    let _back_out = back_out::back_out();
    unrelated_function("alias", |at, root, _, summary| {
        assert_eq!(get_str(summary, "stop_reason"), Some("base_verified"), "{at}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert_eq!(patch, "", "{at}");
        let [reader] = wp463_ladders::rows(summary, "unconfirmed") else {
            panic!("{at}: {summary:?}")
        };
        let why = "the compiler emits nothing that is written with a moved name, and 1 row(s) \
                   differ in more than the sets of lookups: derived_changed `";
        let reason = get_str(reader, "reason").unwrap();
        assert!(reason.starts_with(why), "{at}: {reason}");
    });
}

/// Every compiler would go from 7 to 50 (`ordinary_lookup_start`) or from 50 to
/// 7 (`source_start`). One image only defines the static member.
#[test]
fn a_trial_with_a_side_effect_is_not_published() {
    let _back_out = back_out::back_out();
    check_at("c++20", "trial", &programs::a_trial_with_a_side_effect());
}

/// Every compiler would go from 7 to 9.
#[test]
fn a_check_that_flips_with_every_compiler_is_not_published() {
    let _back_out = back_out::back_out();
    check_at("c++20", "flips", &programs::declared_before_the_use());
}

/// Right images that are not published, a stated limit (`spec/verify.md` §8).
/// Every compiler keeps 7.
#[test]
fn a_right_image_is_not_published_if_a_dependency_opens_the_destination() {
    let _back_out = back_out::back_out();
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
