//! Review probe (round 1): `Reason::Consequence`'s `only` against
//! `spec/verify.md` §7.4: "`only` is true when no other finding of the
//! observer is determinate, no other reason but `tier_rule` applies, and
//! the tier would waive every finding that is not a consequence".

use slip_model::Counter;
use slip_verify::run::acceptance::Reason;

use super::migration::{add_parse, with_overlay};
use super::{FindingKind, existing_declared, existing_report, finding, mismatch};

/// A `mismatch` under a namespace rule whose one `derived_changed` the
/// verify job counted as a consequence with `consequence_only`, and whose
/// ownership is pending (§9.3): a reason other than `tier_rule`.
#[test]
fn zz_review_288_only_is_false_beside_another_reason() {
    let declared = existing_declared(&[], &[]);
    let rules = declared.rules_id();
    let mut s = mismatch(
        1,
        vec![finding(FindingKind::DerivedChanged, 5, "/a.h", "lib::each<int>(int)::<definition>")],
    );
    s.verdict.as_mut().unwrap().rules = rules;
    s.rule_use = Some(slip_model::RuleUse {
        rules,
        uses: vec![],
        kept: vec![],
        named: Vec::new(),
        named_more: [0; 3],
    });
    s.ownership = Some(Vec::new());
    s.ownership_pending = Some(slip_model::ownership::Pending {
        causes: vec!["unsupported ownership/skipped-group-reads-owned-macro".into()],
        file: b"/s/shared.h".to_vec(),
        line: 1,
        column: 1,
    });
    for (name, value) in [
        ("verify.outcome.refused.r1", 1),
        ("verify.findings.consequence", 1),
        ("verify.outcome.consequence_only", 1),
    ] {
        s.counters.push(Counter { name: name.into(), value });
    }
    s.counters.sort_by(|a, b| a.name.cmp(&b.name));
    let mut r = with_overlay(existing_report(&declared, 1), false, false, vec![]);
    add_parse(&mut r, 0, s);
    let a = r.acceptance();
    let reasons = &a.observers[0].reasons;
    eprintln!("reasons {reasons:?}");
    eprintln!("line {:?}", a.consequence_line());
    eprintln!("json {}", slip_model::json::write_compact(&a.to_json()).unwrap());
    assert!(reasons.contains(&Reason::OwnershipPending), "{reasons:?}");
    // The line counts it among the other differences ...
    assert!(a.consequence_line().unwrap().contains("  0 with expected consequences"));
    // ... and §7.4 says `only` is false when a reason other than
    // `tier_rule` applies.
    assert!(
        reasons.iter().any(|r| matches!(r, Reason::Consequence { only: false, .. })),
        "{reasons:?}"
    );
}
