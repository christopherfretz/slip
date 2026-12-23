//! WP-313 review p11: a specialization row alone cannot prove which
//! argument made an NTTP's written type select a binding. WP-4720 commits an
//! `NttpType` key for that substitution (Kiln spec/ast.md §18.14.1) and the
//! digest compares it as a unit (spec/digest.md §2.5).

use super::{Fixture, assert_verdict, groups, oracle, outcome, proc, states, wp261_run};

const WRONG_PRE: &str =
    include_str!("../../../slip_digest/tests/subst_additional_kinds/nttp_type_pre.cpp");

const WRONG_POST: &str =
    include_str!("../../../slip_digest/tests/subst_additional_kinds/nttp_type_post.cpp");

const RULE: &str = "relocate n1::A => n2 :: A";
const NTTP: &str = "bindings in a non-type parameter type of NT<n1::A>";

fn overload_witness(src: &str) -> String {
    src.replace("struct D : Base0 {}; int f(Base0);", "struct D : Base0 {}; char f(Base0);")
        .replace("struct C : Base0 {}; int f(Base0);", "struct C : Base0 {}; long long f(Base0);")
}

fn clang_result(fixture: &Fixture, label: &str, src: &str) -> i32 {
    let input =
        fixture.write(&format!("{label}.cpp"), &format!("{src}\nint main() {{ return a.n; }}"));
    let exe = fixture.path(label);
    let mut clang = oracle::oracle().link();
    clang.args(["-std=c++20", "-o"]).arg(&exe).arg(input);
    let compiled = outcome(clang.output());
    assert_eq!(compiled.code(), Some(0), "{label}: {compiled:?}");
    outcome(proc::built(&exe).output()).code().expect("Clang proof exited")
}

fn check_verify(name: &str, pre: &str, post: &str, rule: &str, findings: &[(&str, &str)]) {
    let (out, report) = wp261_run(name, &[("m.cpp", pre, post)], &[("m.cpp", "")], rule, None);
    if findings.is_empty() {
        assert_verdict(&out, &report, "verified");
        assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    } else {
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    }
    assert_eq!(
        groups(&report)
            .iter()
            .map(|(kind, name)| (kind.as_str(), name.as_str()))
            .collect::<Vec<_>>(),
        findings,
        "{name}"
    );
}

/// Equal int results hide the rebinding. Giving the functions distinct return
/// types witnesses the selected overload without changing their candidates.
#[test]
fn wp313_nttp_type_rebinding_is_refused() {
    let proof = Fixture::new("wp313-nttp-adl-clang");
    assert_eq!(clang_result(&proof, "old_plain", WRONG_PRE), 4);
    assert_eq!(clang_result(&proof, "new_plain", WRONG_POST), 4);
    assert_eq!(clang_result(&proof, "old_proof", &overload_witness(WRONG_PRE)), 1);
    assert_eq!(clang_result(&proof, "new_proof", &overload_witness(WRONG_POST)), 8);
    check_verify("wp313-nttp-adl", WRONG_PRE, WRONG_POST, RULE, &[("derived_changed", NTTP)]);
}

/// A move that keeps the overload Clang selects leaves the committed
/// `Substituted` key's bindings equal, so the image verifies.
#[test]
fn wp313_nttp_type_rebinding_controls() {
    let proof = Fixture::new("wp313-nttp-adl-controls");
    let staying_adl = WRONG_PRE.replace("struct A ", "struct B ").replace("n1::A", "n1::B");
    assert_eq!(clang_result(&proof, "same_overload", &overload_witness(&staying_adl)), 1);
    check_verify("wp313-nttp-same-adl", WRONG_PRE, &staying_adl, "relocate n1::A => n1 :: B", &[]);

    let [pre, post] = [WRONG_PRE, WRONG_POST].map(|s| s.replace("decltype(f(mk<T>()))", "int"));
    for (label, src) in [("plain_type_old", &pre), ("plain_type_new", &post)] {
        assert_eq!(clang_result(&proof, label, src), 4);
    }
    check_verify("wp313-nttp-type-absent", &pre, &post, RULE, &[]);
}

fn constexpr_calls(src: &str) -> String {
    src.replace("template <class T> T mk();", "template<class T> constexpr T mk() { return {}; }")
        .replace(" f(Base0);", " f(Base0) { return 1; }")
        .replace("int f(", "constexpr int f(")
        .replace("char f(", "constexpr char f(")
        .replace("long long f(", "constexpr long long f(")
}

const PARAMETER: &str = "template <class T, decltype(f(mk<T>())) N>";
const APPLICATIONS: &str = "NT<n1::A, 0> a; NT<n1::D, 0> d; NT<n2::C, 0> c;";

#[test]
fn wp313_nttp_type_variant_probes() {
    struct Variant {
        label: &'static str,
        parameter: &'static str,
        applications: &'static str,
        findings: &'static [(&'static str, &'static str)],
    }

    let variants = [
        Variant {
            label: "direct_decltype",
            parameter: "template<class T, decltype(f(T{})) N>",
            applications: APPLICATIONS,
            findings: &[("derived_changed", NTTP)],
        },
        Variant {
            label: "auto_deduction",
            parameter: "template<class T, auto N = f(mk<T>())>",
            applications: "NT<n1::A> a; NT<n1::D> d; NT<n2::C> c;",
            findings: &[("derived_changed", "bindings in default argument 2 of NT for <n1::A>")],
        },
        Variant {
            label: "through_alias",
            parameter: "template<class T> using Arg = decltype(f(mk<T>()));\n
                        template<class T, Arg<T> N>",
            applications: APPLICATIONS,
            // The NttpType key delegates to the alias key (Kiln §18.14.1), so
            // the rebinding is reported once, on the alias unit.
            findings: &[("derived_changed", "bindings in alias Arg<n1::A>")],
        },
        Variant {
            label: "within_class_partial",
            parameter: "template<class> struct Outer;\n
                        template<class T> struct Outer<T*> {\n
                            template<decltype(f(mk<T>())) N>",
            applications: "};\nOuter<n1::A*>::NT<0> a; Outer<n1::D*>::NT<0> d; Outer<n2::C*>::NT<0> c;",
            findings: &[
                ("derived_changed", "Outer<n1::A *>::<definition>::<operands>"),
                ("derived_changed", "Outer<n1::A *>::NT::<operands>"),
            ],
        },
    ];

    let proof = Fixture::new("wp313-nttp-variants-clang");
    for Variant { label, parameter, applications, findings } in variants {
        let pre = WRONG_PRE.replace(PARAMETER, parameter).replace(APPLICATIONS, applications);
        let post = WRONG_POST.replace(PARAMETER, parameter).replace(
            &APPLICATIONS.replace("n1::A", "n2::A"),
            &applications.replace("n1::A", "n2::A"),
        );
        let [pre_witness, post_witness] = [&pre, &post].map(|s| overload_witness(s));
        let [pre, post, pre_witness, post_witness] = [pre, post, pre_witness, post_witness]
            .map(|s| if label == "auto_deduction" { constexpr_calls(&s) } else { s });
        for (side, source, witness, selected) in
            [("old", &pre, &pre_witness, 1), ("new", &post, &post_witness, 8)]
        {
            assert_eq!(clang_result(&proof, &format!("{label}_{side}"), source), 4);
            assert_eq!(clang_result(&proof, &format!("{label}_{side}_proof"), witness), selected);
        }
        check_verify(label, &pre, &post, RULE, findings);
    }
}
