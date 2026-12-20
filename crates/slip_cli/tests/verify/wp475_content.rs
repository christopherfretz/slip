//! WP-475. Every assertion resolves to the same canonical condition.
//! Only the written template arguments change.
use super::{Fixture, assert_verdict, groups, image, states};

#[test]
fn wp475_changed_and_added_assertion_operands_are_determinate_findings() {
    let pre = r#"
        struct It { using cat = int; };
        struct Jt { using cat = int; };
        struct Kt { using cat = int; };
        template<class A, class B> struct same { static constexpr bool value = true; };
        template<class I> using Same = same<typename I::cat, int>;
        using q1 = Same<It>; using q2 = Same<Jt>; using q3 = Same<Kt>;
        static_assert(Same<It>::value, "");
        static_assert(Same<Jt>::value, "");
    "#;
    for (name, post, removed) in [
        ("change", pre.replace("Same<Jt>::value", "Same<Kt>::value"), true),
        ("add", format!("{pre} static_assert(Same<Kt>::value, \"\");"), false),
    ] {
        let f = Fixture::new(&format!("wp475-assert-{name}"));
        f.write("s/main.cpp", pre);
        f.write("post/main.cpp", &post);
        f.db(&["main.cpp"]);
        let plan = f.parse();
        let (out, report) = f.verify_report(&plan, &image(&f, &mut Vec::new()));
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
        assert!(out.stderr.contains("0 indeterminate"), "{out:?}");
        let g = groups(&report);
        // A one-sided operand goes with its added or removed parent (§4 step 3).
        let found = |kind: &str| g.iter().any(|(k, n)| k == kind && n == "<static_assert>");
        assert!(found("added"), "{g:?}");
        assert_eq!(found("removed"), removed, "{g:?}");
    }
}
