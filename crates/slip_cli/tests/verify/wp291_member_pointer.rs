//! Kiln WP-4282 records the operand binding of a substituted member-pointer
//! qualifier. The verification groups include its change, alongside any
//! unread substitution keys reported by the same case.

use super::{Fixture, assert_verdict, groups, oracle, run_bounded, states, wp261_run};

const SUBJECT: &str = "namespace n { struct S { struct X {}; }; }\n";
const INHERITED_SUBJECT: &str = "struct Base { struct X {}; };\n\
    namespace n { struct S : Base { struct X {}; }; }\n";
const CONCEPT_FINDINGS: &[(&str, &str)] = &[
    ("changed", "b"),
    ("derived_changed", "HasMP::<operands>"),
    ("derived_changed", "b::<value>"),
    ("derived_indeterminate", "<substitution kind satisfaction>"),
];

fn check(name: &str, subject: &str, body: &str, witnesses: [&str; 2], expected: &[(&str, &str)]) {
    let pre = format!("{subject}{body}");
    let post = pre.replacen("struct X {}; }; }\n", "struct h {}; }; }\n", 1);
    assert_ne!(pre, post);

    // The independent witnesses establish the meaning of each image. The
    // declarations observed by Slip stay byte-for-byte as in the reduction.
    let proof = Fixture::scratch(&format!("{name}-clang"));
    for (side, source, witness) in [("pre", &pre, witnesses[0]), ("post", &post, witnesses[1])] {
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
    let actual = groups(&report);
    let actual: Vec<_> = actual.iter().map(|(kind, unit)| (kind.as_str(), unit.as_str())).collect();
    assert_eq!(actual, expected, "{name}: {out:?}");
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
            ("derived_changed", "v<n::S, void>::<definition>"),
            ("derived_changed", "v<n::S, void>::<value>"),
            // WP-4670 PR2 records a failed PartialMatch key in place of the
            // WP-4530 reached-lookup miss on the pattern's operand unit.
            (
                "derived_indeterminate",
                "bindings in the match of v<type-parameter-0-0, \
                 decltype(void(sizeof(int T::X::*)))> for <n::S, void>",
            ),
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
            ("derived_indeterminate", "<substitution kind default_arg>"),
        ],
    );
}
