//! Kiln WP-4282 records the operand binding of a substituted member-pointer
//! qualifier. WP-313 reads the corresponding substitution keys. An
//! unsatisfied check with an unresolved row still fails closed.

use super::{
    Fixture, assert_verdict, get, groups, oracle, run_bounded, states, str_at, u64_at, wp261_run,
};

const SUBJECT: &str = "namespace n { struct S { struct X {}; }; }\n";
const INHERITED_SUBJECT: &str = "struct Base { struct X {}; };\n\
    namespace n { struct S : Base { struct X {}; }; }\n";
const CONCEPT_FINDINGS: &[(&str, &str)] = &[
    ("changed", "b"),
    ("derived_changed", "HasMP::<operands>"),
    ("derived_changed", "b::<value>"),
    ("derived_changed", "bindings in the satisfaction of HasMP<n::S>"),
];

fn check(name: &str, subject: &str, body: &str, witnesses: [&str; 2], expected: &[(&str, &str)]) {
    let pre = format!("{subject}{body}");
    let post = pre.replacen("struct X {}; }; }\n", "struct h {}; }; }\n", 1);
    assert_ne!(pre, post);
    let control = pre.replace("namespace n ", "namespace m ").replace("n::", "m::");
    let control_witness = witnesses[0].replace("n::", "m::");

    // The independent witnesses establish the meaning of each image. The
    // declarations observed by Slip stay byte-for-byte as in the reduction.
    let proof = Fixture::scratch(&format!("{name}-clang"));
    for (side, source, witness) in [
        ("pre", &pre, witnesses[0]),
        ("post", &post, witnesses[1]),
        ("control", &control, control_witness.as_str()),
    ] {
        let path = proof.join(format!("{side}.cpp"));
        std::fs::write(&path, format!("{source}static_assert({witness});\n")).unwrap();
        let mut clang = oracle::oracle().compile();
        clang.env("TMPDIR", proof.path()).args(["-std=c++20", "-fsyntax-only"]).arg(path);
        let out = run_bounded(clang);
        assert_eq!(out.code(), Some(0), "{name}, {side}: {out:?}");
    }

    let (out, report) = wp261_run(
        name,
        &[("main.cpp", &pre, &post)],
        &[("main.cpp", "-I. -Idep")],
        "relocate n::S::X => n::S :: h",
        None,
    );
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0], "{name}: {out:?}");
    assert_eq!(u64_at(&report, "observers.indeterminate_only"), 0, "{name}: {out:?}");
    assert_eq!(u64_at(&report, "findings.total"), expected.len() as u64, "{name}: {out:?}");
    let actual = groups(&report);
    let actual: Vec<_> = actual.iter().map(|(kind, unit)| (kind.as_str(), unit.as_str())).collect();
    assert_eq!(actual, expected, "{name}: {out:?}");
    if expected == CONCEPT_FINDINGS {
        let satisfaction = get(&report, "findings.groups").as_array().unwrap().last().unwrap();
        assert_eq!(str_at(satisfaction, "where.pre.what"), "", "{name}: {out:?}");
        // WP-494 compares the changed satisfaction outcome even when
        // the post substitution has an unresolved row. The incomplete
        // evidence still has to appear among the reasons for refusal.
        assert_eq!(str_at(satisfaction, "where.post.what"), "", "{name}: {out:?}");
        assert_eq!(str_at(satisfaction, "field"), "head", "{name}: {out:?}");
        assert!(
            out.stdout.lines().any(|line| line
                == "not_waived r1 unaccounted substitution/row-unresolved derived_changed observers 1 keys 1"),
            "{name}: {out:?}"
        );
    }

    let (out, report) = wp261_run(
        &format!("{name}-control"),
        &[("main.cpp", &pre, &control)],
        &[("main.cpp", "-I. -Idep")],
        "relocate n => :: m",
        None,
    );
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0], "{name}: {out:?}");
    assert_eq!(u64_at(&report, "findings.total"), 0, "{name}: {out:?}");
    assert!(groups(&report).is_empty(), "{name}: {out:?}");
}

#[test]
fn wp291_wp4282_concept_requires_member_pointer_is_refused() {
    check(
        "wp4282-concept-requires",
        SUBJECT,
        "template<class T> concept HasMP = requires { sizeof(int T::X::*); };\n\
         constexpr bool b = HasMP<n::S>;\n",
        ["b", "!b"],
        CONCEPT_FINDINGS,
    );
}

#[test]
fn wp291_wp4282_plain_concept_member_pointer_is_refused() {
    check(
        "wp4282-concept-plain",
        SUBJECT,
        "template<class T> concept HasMP = sizeof(int T::X::*) > 0;\n\
         constexpr bool b = HasMP<n::S>;\n",
        ["b", "!b"],
        CONCEPT_FINDINGS,
    );
}

#[test]
fn wp291_wp4282_variable_partial_member_pointer_is_refused() {
    check(
        "wp4282-variable-partial",
        SUBJECT,
        "template<class T, class U> constexpr bool v = false;\n\
         template<class T> constexpr bool v<T, decltype(void(sizeof(int T::X::*)))> = true;\n\
         constexpr bool b = v<n::S, void>;\n",
        ["b", "!b"],
        &[
            ("derived_changed", "b::<value>"),
            // Kiln WP-4670 PR2 supplies the failed match in place of the
            // WP-4530 operand miss. It shares the successful match's key.
            (
                "derived_changed",
                "bindings in the match of v<type-parameter-0-0, decltype(void(sizeof(int T::X::*)))> for <n::S, void>",
            ),
            ("derived_changed", "v<n::S, void>::<definition>"),
            ("derived_changed", "v<n::S, void>::<value>"),
        ],
    );
}

#[test]
fn wp291_wp4282_class_default_member_pointer_is_refused() {
    check(
        "wp4282-class-default",
        INHERITED_SUBJECT,
        "template<class T, class U = int T::X::*> struct C { using type = U; };\n\
         using Observed = C<n::S>;\n",
        ["!__is_same(Observed::type, int Base::X::*)", "__is_same(Observed::type, int Base::X::*)"],
        &[
            ("changed", "Observed"),
            ("derived_changed", "C::<operands>"),
            ("derived_changed", "bindings in default argument 2 of C for <n::S>"),
        ],
    );
}
