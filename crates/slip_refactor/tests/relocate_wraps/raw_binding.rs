//! The interim spelling distinction for an inline member (ledger row 73).

use crate::wraps_driver::{rule, run_once_with};
use slip_model::editset::SetState;
use slip_model::migrate::MigrateRule;

const INLINE_V1: &[(&str, &str)] = &[
    (
        "a.h",
        "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\ninline int m() { return 2; }\n} }\n",
    ),
    ("a.cpp", "#include \"a.h\"\n"),
];

#[test]
fn policy_spellings_of_an_inline_member() {
    let cases = [
        ("stay legacy::v1::s()\n", Some("policy: stay legacy::v1::s() names no entity")),
        ("stay legacy::v1::s\n", None),
        ("stay legacy::s()\n", None),
        ("stay legacy::s\n", None),
    ];
    for (index, (policy, rejection)) in cases.into_iter().enumerate() {
        let result =
            run_once_with(&rule(), &format!("wp297-spell-{index}"), policy, INLINE_V1, None);
        assert_eq!(result.fold_error.as_deref(), rejection, "{policy:?}");
        assert_eq!(
            result.edit_set.as_ref().map(|set| set.state),
            rejection.is_none().then_some(SetState::Refused),
            "{policy:?}"
        );
        let refusals: Vec<_> = result.rendered_refusals.iter().map(String::as_str).collect();
        let expected: &[&str] = if rejection.is_none() {
            &["refuse(stay_not_honoured) a.h:2:1 pin legacy::m()"]
        } else {
            &[]
        };
        assert_eq!(refusals, expected, "{policy:?}");
    }
}

#[test]
fn bound_inline_policy_can_still_refuse_before_planning() {
    let rule = MigrateRule::parse("legacy", "acme::v2").unwrap();
    let result =
        run_once_with(&rule, "wp297-bound-to-tail", "stay legacy::v1::s\n", INLINE_V1, None);
    assert_eq!(
        result.fold_error.as_deref(),
        Some(
            "fold: to_tail: `--to` writes `acme::v2` past the parent of `--from`; a tail of more than one component is refused until Kiln records each opening's header (kiln/opening-header)"
        )
    );
    assert!(result.edit_set.is_none());
    assert!(result.rendered_refusals.is_empty());
    for &(file, source) in INLINE_V1 {
        assert_eq!(result.actual_post[file], source.as_bytes(), "{file}");
    }
}
