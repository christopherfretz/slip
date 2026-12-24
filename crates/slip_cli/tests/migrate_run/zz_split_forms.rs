//! Probes: forms that `spec/migrate.md` §11.4 lists as keeping one symbol.
use super::*;

const ARG: &str = "std::enable_if_t<detail::Info<X>::value == 4, int>";

fn more(only: &[&str]) -> Program {
    let mut all = Program::default();
    let forms = [
        (
            "requires_type_argument",
            "",
            format!(
                "template <class X> requires std::is_same_v<{ARG}, int> inline int @(int m) BODY"
            ),
        ),
        (
            "trailing_requires_type_argument",
            "",
            format!(
                "template <class X> inline int @(int m) requires std::is_same_v<{ARG}, int> BODY"
            ),
        ),
        (
            "constrained_with_argument",
            "template <class A, class B> concept Same = std::is_same_v<A, B>;",
            format!("template <class X, detail::Same<{ARG}> Y = int> inline int @(int m) BODY"),
        ),
    ];
    for (name, detail, text) in &forms {
        if only.contains(name) {
            let [stays, moves] = [("has", HAS), ("kas", KAS)]
                .map(|(function, body)| text.replace('@', function).replace("BODY", body));
            all.add(name, detail, &stays, &moves, true);
        }
    }
    if only.contains(&"alias_of_whole_in_the_mover") {
        all.add(
            "alias_of_whole_in_the_mover",
            "",
            &format!("template <class X> inline {ARG} has(int m) {HAS}"),
            &format!(
                "template <class V> using En = {};\ntemplate <class X> inline En<X> kas(int m) {KAS}",
                ARG.replace("<X>", "<V>")
            ),
            true,
        );
    }
    all
}

#[test]
fn zz_split_a_requires_clause_with_a_type_argument() {
    let program = more(&["requires_type_argument", "trailing_requires_type_argument"]);
    for mode in MODES {
        values("zz-requires", mode, Case::Split, "c++20", &program);
    }
}

#[test]
fn zz_split_a_constrained_parameter_with_an_argument() {
    let program = more(&["constrained_with_argument"]);
    for mode in MODES {
        values("zz-constrained", mode, Case::Split, "c++20", &program);
    }
}

#[test]
fn zz_split_an_alias_template_that_is_the_whole_type() {
    let program = more(&["alias_of_whole_in_the_mover"]);
    for mode in MODES {
        values("zz-alias", mode, Case::Split, "c++20", &program);
        values("zz-alias", mode, Case::Split, "c++17", &program);
    }
}

/// Every form of the table at the other standards.
#[test]
fn zz_split_every_form_at_the_other_standards() {
    let mut old = Program::default();
    old.add_forms(SPLIT, true);
    old.add_forms(WHOLE, false);
    let moves = format!("template <class X> inline {TYPE} kas(int m) {KAS}");
    for (name, stays) in ELSEWHERE {
        old.add(name, "", &stays.replace('R', TYPE), &moves, true);
    }
    values("zz-all", ORDINARY, Case::Split, "c++17", &old);
    values("zz-all", ORDINARY, Case::Split, "c++23", &all_forms());
    let mut noexcept = Program::default();
    noexcept.add_forms(NOT_GCC_13, true);
    values("zz-noexcept", ORDINARY, Case::Split, "c++17", &noexcept);
    values("zz-noexcept", ORDINARY, Case::Split, "c++23", &forms_without_gcc_13());
}

/// Is the name respelled in each form that keeps one symbol?
#[test]
fn zz_split_the_harmless_forms_are_respelled() {
    let program = all_forms();
    for mode in MODES {
        let root = test_root(&format!("zz-respelled{}", mode.1.concat()));
        let (_, image) = migrated(&root, "c++20", mode, &program.files(), &program.policy);
        let has = fs::read_to_string(image.unwrap().join("has.h")).unwrap();
        println!("=== {:?}\n{has}", mode.1);
        for (name, _) in &program.forms {
            let at = has.find(&format!("namespace {name} {{")).unwrap();
            let rest = &has[at + 10..];
            let own = &rest[..rest.find("namespace legacy").unwrap_or(rest.len())];
            assert!(own.contains("acme::md::"), "{name}: {own}");
            assert!(!own.contains(" detail::") && !own.contains("(detail::"), "{name}: {own}");
        }
    }
}
