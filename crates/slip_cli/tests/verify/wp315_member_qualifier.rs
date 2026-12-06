//! WP-315: the written qualifier of an out-of-line partial member can
//! name an entity that its converted value no longer identifies.

use super::{Fixture, assert_verdict, groups, oracle, run_bounded, states, wp261_run};

fn source(namespace: &str, qualifier: &str) -> String {
    format!(
        "namespace {namespace} {{ constexpr bool yes = true; constexpr bool other = true; }}
template<class T, bool B> struct P;
template<class T> struct P<T, true> {{ int f(); }};
template<class T> int P<T, {qualifier}>::f() {{ return 1; }}
"
    )
}

fn clang_accepts(name: &str, images: &[&str]) {
    let proof = Fixture::scratch(name);
    for (index, source) in images.iter().enumerate() {
        let path = proof.join(format!("{index}.cpp"));
        std::fs::write(&path, source).unwrap();
        let mut clang = oracle::oracle().compile();
        clang.env("TMPDIR", proof.path()).args(["-std=c++20", "-fsyntax-only"]).arg(path);
        let out = run_bounded(clang);
        assert_eq!(out.code(), Some(0), "{name} image {index}: {out:?}");
    }
}

#[test]
fn wp315_literal_and_named_member_qualifiers_are_determinate() {
    for (name, written, moved) in
        [("wp315-literal", "true", "true"), ("wp315-named-twin", "n::yes", "mason::yes")]
    {
        let pre = source("n", written);
        let post = source("mason", moved);
        clang_accepts(name, &[&pre, &post]);
        let (out, report) = wp261_run(
            name,
            &[("main.cpp", &pre, &post)],
            &[("main.cpp", "")],
            "relocate n => :: mason",
            None,
        );
        assert_verdict(&out, &report, "verified");
        assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
        assert!(groups(&report).is_empty(), "{out:?}");
    }
}

#[test]
fn wp315_named_qualifier_preserves_the_moved_binding() {
    let pre = source("legacy", "legacy::yes");
    let good = source("mason", "mason::yes");
    let wrong = source("mason", "mason::other");
    clang_accepts("wp315-named-clang", &[&pre, &good, &wrong]);
    let rule = "relocate legacy => :: mason";
    let tus = [("main.cpp", "")];
    let (out, report) = wp261_run("wp315-named", &[("main.cpp", &pre, &good)], &tus, rule, None);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");

    let (out, report) = wp261_run("wp315-rebound", &[("main.cpp", &pre, &wrong)], &tus, rule, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    let findings = groups(&report);
    let findings: Vec<_> =
        findings.iter().map(|(kind, name)| (kind.as_str(), name.as_str())).collect();
    assert_eq!(
        findings,
        [
            ("changed", "P<type-parameter-0-0, true>::f()"),
            ("derived_changed", "P<type-parameter-0-0, true>::f()::<operands>"),
        ],
        "{out:?}"
    );
}
