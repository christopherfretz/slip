//! What the judged engine and the site ladders publish of a class that moves
//! and is an argument of a lookup in a substitution that fails: the programs
//! of `common/failed_lookup.rs`, which has their values. `verify` asks for the
//! reason of each refusal (`verify/failed_lookup.rs`).
//!
//! With `--records-only` both modes publish nothing of a program that verify refuses,
//! wrong or right. Without it the compiler of the reader's own command decides
//! (`unrelated_function`, and `closed_world_limits.rs`).
//! The one pass has no `--records-only`. Of the programs that it refuses too the list
//! is asserted ([`check_lists`]). A family of which it publishes a program is still
//! asked with `--back-out` (`docs/wp/WP-1070.md`).
//! No result depends on the standard. Each program runs at C++20, and one of
//! each family at C++17 and C++23 too. Programs with two `relocate` lines are
//! not here, because a run takes one pair of names.
use super::built::{gcc, with_linker};
use super::failed_lookup_programs::{
    self as programs, BY_OUTCOME, Program, ROW, UNRESOLVED, VERIFIED,
};
use super::lost_calls::{one_pass_changes_the_value_with_gcc, one_pass_refuses};
use super::one_pass_lists::{List, list_of, one_pass_in};
use super::wp438_judge::{run_text, run_with_standard};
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
    check_in(&MODES, standard, family, programs);
}

fn check_in(modes: &[Mode], standard: &str, family: &str, programs: &[Program]) {
    for p in programs {
        for &(mode, options) in modes {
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

/// The one pass ends with a list and publishes nothing of any program. `causes` has
/// the name of each with what its list names. The ladders are asked as [`check_at`]
/// does. The first program runs in `others` too.
fn check_lists(family: &str, programs: &[Program], causes: &[(&str, &[&str])], others: &[&str]) {
    let names: Vec<_> = programs.iter().map(|p| &*p.name).collect();
    assert_eq!(names, causes.iter().map(|(name, _)| *name).collect::<Vec<_>>());
    let first = others.iter().map(|standard| (*standard, 0));
    for (standard, n) in (0..programs.len()).map(|n| ("c++20", n)).chain(first) {
        let p = &programs[n];
        check_in(&MODES[1..], standard, family, &programs[n..=n]);
        let at = format!("failed-lookup-{family}-{}-one-pass-{standard}", p.name);
        assert_eq!(list(&at, p, standard).causes, causes[n].1, "{at}");
    }
}

/// The list with which the one pass ends for `p`.
fn list(at: &str, p: &Program, standard: &str) -> List {
    let root = test_root(at);
    let options = one_pass_in(&root, &[]);
    let options: Vec<_> = options.iter().map(String::as_str).collect();
    let main = p.main.replace("HEADER", "dep/dep.h");
    let dep = [("dep/dep.h", &*p.dep)];
    let ended = run_text(&root, "40", &main, "", &dep, (&options, standard), |_| {});
    list_of(&root, &ended)
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 9. For `plain` and
/// `destructor` Clang would go to 9 as well.
///
/// one pass publishes: see WP-1070. It refuses `plain` and `destructor` only.
#[test]
fn a_function_declared_behind_the_use_is_not_published() {
    let _back_out = back_out::back_out();
    check("behind-the-use", &programs::declared_behind_the_use());
    check("by-the-unit", &[programs::declared_by_the_unit()]);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 9.
///
/// one pass publishes: see WP-1070. It publishes each of them.
#[test]
fn a_function_declared_behind_the_use_is_not_published_however_it_is_declared() {
    let _back_out = back_out::back_out();
    check("ways", &programs::ways_into_the_namespace());
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 50. The one pass
/// publishes the two with a constraint, which the next test has, and no other.
///
/// one pass publishes: see WP-1070. Those two are why this test keeps `--back-out`.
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
    // Each operator has a line of its own, and its check is on the next one.
    let lines = |first: usize, last: usize| -> Vec<_> {
        let lines = (first..=last).step_by(2);
        lines.map(|line| format!("DerivedIndeterminate dep/dep.h:{line}")).collect()
    };
    let lines = [lines(14, 24), lines(12, 16), lines(34, 82)];
    let lines = lines.each_ref().map(|all| all.iter().map(String::as_str).collect::<Vec<_>>());
    let [comparisons, scoped, plain] = &lines;
    let causes =
        [("comparisons", &comparisons[..]), ("scoped", &scoped[..]), ("plain", &plain[..])];
    let programs = programs::built_in_operators(false);
    check_lists("operators", &programs, &causes, &["c++17", "c++23"]);
}

/// Every compiler would go from 7 to 50. A run stops with `fold_error` at a
/// lookup whose routes are not complete, with or without the destination in the
/// dependency, so only verify can show the row of those.
#[test]
fn a_lookup_that_many_directives_lead_to_is_not_published() {
    let mut programs = programs::many_routes();
    programs.retain(|p| p.name.starts_with("complete"));
    assert_eq!(programs.len(), 2);
    let complete: &[_] = &[
        "DerivedIndeterminate dep/dep.h:21",
        "DerivedOnlyPost dep/dep.h:16",
        "SideEffectUnplaced dep/dep.h:17",
        "digest_different dep/dep.h:16",
    ];
    let causes =
        [("complete", complete), ("complete_order", &["DerivedIndeterminate dep/dep.h:22"])];
    check_lists("routes", &programs, &causes, &["c++17", "c++23"]);
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 7 to 50, and to 9 where
/// the class is completed behind the use.
///
/// one pass publishes: see WP-1070. It publishes `completed_base`.
#[test]
fn a_function_in_another_namespace_of_the_move_is_not_published() {
    let _back_out = back_out::back_out();
    check("another-namespace", &programs::another_namespace_of_the_move());
}

/// Clang 19 keeps 7. GCC 13 and GCC 14 would go from 50 to 7, and in the
/// programs that declare the function behind the use from 9 to 7.
///
/// one pass publishes: see WP-1070. It publishes the four
/// programs whose name starts with `late`.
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
///
/// one pass publishes: see WP-1070. Of the 9 it publishes
/// `later_alias` and `later_class`.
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
/// The engine refuses it for `causes` there. `judged` gets the program, for the one
/// pass, in which the digest decides about the row.
fn unrelated_function(name: &str, causes: &[&str], judged: impl Fn(&str, &Program, &str)) {
    let [engine, ladders] = MODES;
    let mut p = programs::known_wrong().into_iter().find(|p| p.name == name).unwrap();
    let line =
        |l: &str| if l.contains("acme") { l.replace("int hit(", "int hat(") } else { l.into() };
    p.dep = p.dep.lines().map(line).collect::<Vec<_>>().join("\n") + "\n";
    assert!(p.dep.contains("int hat("), "{}", p.dep);
    let main = p.main.replace("HEADER", "dep/dep.h");
    let dep = [("dep/dep.h", &*p.dep)];
    for standard in ["c++17", "c++20", "c++23"] {
        for rounds in ["", "40"] {
            let at = |mode| format!("failed-lookup-unrelated-{name}-{mode}{rounds}-{standard}");
            let at_ladders = at(ladders.0);
            let root = test_root(&at_ladders);
            let summary = run_with_standard(&root, rounds, &main, "", &dep, ladders.1, standard);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert_eq!(lost(&at_ladders, &summary, &patch), ["finding: DerivedChanged"]);
            // The digest and `--records-only` exclude each other.
            let at_engine = at(engine.0);
            let root = test_root(&at_engine);
            let list = root.join("rounds").into_os_string().into_string().unwrap();
            let options = [engine.1, &["--rounds-dir", &list]].concat();
            let ended = run_text(&root, rounds, &main, "", &dep, (&options, standard), |_| {});
            assert_eq!(list_of(&root, &ended).causes, causes, "{at_engine}");
        }
        judged(&format!("failed-lookup-unrelated-{name}-one-pass-{standard}"), &p, standard);
    }
}

#[test]
fn wp802_an_unrelated_function_and_a_later_class_are_published() {
    unrelated_function("later_class", &["DerivedChanged dep/dep.h:10"], |at, p, standard| {
        let root = test_root(at);
        let main = p.main.replace("HEADER", "dep/dep.h");
        let dep = [("dep/dep.h", &*p.dep)];
        let summary = run_with_standard(&root, "40", &main, "", &dep, &ONE_PASS, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}");
        let image = published(&root);
        let gcc = gcc("a right image beside an unrelated function").map(|gcc| with_linker(&gcc));
        for compiler in [oracle::oracle().link()].into_iter().chain(gcc) {
            assert_eq!(code_at(standard, &root, compiler, &image), Some(7), "{at}");
        }
    });
}

/// The code of this program has no moved name, and the row that differs is a
/// `derived_changed` one: it may stand for another choice in an instantiation, so
/// the reader stays refused though its code is equal (WP-907 §1 rule 1).
#[test]
fn wp907_known_loss_an_unrelated_function_in_the_destination() {
    let causes = &["DerivedChanged dep/dep.h:8"];
    unrelated_function("alias", causes, |at, p, standard| {
        let list = list(at, p, standard);
        // The digest is equal: no item is its own.
        assert_eq!(list.causes, causes, "{at}");
        assert_eq!(list.said, ["DerivedChanged: bindings in alias al<legacy::E>"], "{at}");
    });
}

/// Every compiler would go from 7 to 50 (`ordinary_lookup_start`) or from 50 to
/// 7 (`source_start`). One image only defines the static member.
#[test]
fn a_trial_with_a_side_effect_is_not_published() {
    let causes: [(_, &[_]); 2] = [
        ("ordinary_lookup_start", &["DerivedOnlyPost dep/dep.h:2", "digest_different dep/dep.h:2"]),
        ("source_start", &["DerivedOnlyPre dep/dep.h:2", "digest_different dep/dep.h:2"]),
    ];
    check_lists("trial", &programs::a_trial_with_a_side_effect(), &causes, &[]);
}

/// Every compiler would go from 7 to 9.
#[test]
fn a_check_that_flips_with_every_compiler_is_not_published() {
    let causes: [(_, &[_]); 4] = [
        (
            "deduction_first",
            &[
                "DerivedChanged dep/dep.h:13",
                "DerivedChanged dep/dep.h:15",
                "digest_different dep/dep.h:15",
            ],
        ),
        ("requires_first", &["DerivedChanged dep/dep.h:13", "digest_different dep/dep.h:13"]),
        (
            "later_class_first",
            &[
                "DerivedChanged dep/dep.h:10",
                "DerivedChanged dep/dep.h:11",
                "DerivedChanged dep/dep.h:9",
                "digest_different dep/dep.h:13",
            ],
        ),
        (
            "later_alias_first",
            &[
                "DerivedChanged dep/dep.h:10",
                "DerivedChanged dep/dep.h:9",
                "digest_different dep/dep.h:13",
            ],
        ),
    ];
    check_lists("flips", &programs::declared_before_the_use(), &causes, &[]);
}

/// Right images that are not published, a stated limit (`spec/verify.md` §8).
/// Every compiler keeps 7.
///
/// one pass publishes: see WP-1070. It publishes `late_empty`,
/// and the image is right.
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
