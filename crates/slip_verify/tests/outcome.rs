//! The `verified-by-outcome` tier, `spec/verify.md` §4 step 5 (WP-342):
//! a positive census and a negative for each of R1 to R5, including the
//! causes that are never waived (a reader failure, a key with no account,
//! a disallowed outcome, Kiln's spec-row miss).

use slip_model::digests::{Group, GroupClass, Unit};
use slip_model::keys::KeyKind;
use slip_model::verdict::{Finding, FindingKind, Waived, WaivedTemplate};
use slip_model::{Counter, Digest};
use slip_verify::outcome::{self, Image, KeyFacts, Refused, by_outcome};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn finding(kind: FindingKind, key: u8) -> Finding {
    Finding {
        kind,
        key: Some(d(key)),
        file: b"a.h".to_vec(),
        pre: Some(d(200)),
        post: Some(d(200)),
        name: String::new(),
        location: None,
    }
}

fn facts(key: u8, causes: &[&str], template: &str) -> KeyFacts {
    KeyFacts {
        key: d(key),
        kinds: vec![KeyKind::Substitution],
        causes: causes.iter().map(|c| (*c).to_owned()).collect(),
        subst_kind: "class".to_owned(),
        template: template.to_owned(),
    }
}

fn group(units: &[(u8, u8)]) -> Group {
    let mut list: Vec<Unit> = units
        .iter()
        .map(|&(k, dg)| Unit { key: d(k), digest: d(dg), flags: Unit::INDETERMINATE })
        .collect();
    list.sort_by_key(|u| (u.key, u.digest));
    Group {
        class: GroupClass::Derived,
        file: b"a.h".to_vec(),
        count: list.len() as u64,
        indeterminate: list.len() as u64,
        digest: d(0),
        units: Some(list),
    }
}

fn counters(unheld: u64) -> Vec<Counter> {
    outcome::PRECONDITIONS
        .iter()
        .map(|n| Counter {
            name: (*n).to_owned(),
            value: if *n == "digest.instantiated.unheld" { unheld } else { 0 },
        })
        .collect()
}

const UNACC: &str = "unaccounted substitution/unaccounted";
const DIVERGED: &str = "unaccounted substitution/diverged";

/// One case: the findings, each image's key facts, groups and counters.
struct Case {
    findings: Vec<Finding>,
    pre: Vec<KeyFacts>,
    post: Vec<KeyFacts>,
    pre_group: Group,
    post_group: Group,
    pre_counters: Vec<Counter>,
    post_counters: Vec<Counter>,
}

impl Case {
    /// Two waivable keys, 1 and 2, the same units in both images.
    fn good() -> Self {
        Case {
            findings: vec![
                finding(FindingKind::DerivedIndeterminate, 1),
                finding(FindingKind::DerivedIndeterminate, 2),
            ],
            pre: vec![facts(1, &[UNACC], "vector"), facts(2, &[DIVERGED], "map")],
            post: vec![facts(1, &[UNACC, DIVERGED], "vector"), facts(2, &[DIVERGED], "map")],
            pre_group: group(&[(1, 10), (2, 20), (3, 30)]),
            post_group: group(&[(1, 10), (2, 20), (3, 30)]),
            pre_counters: counters(0),
            post_counters: counters(0),
        }
    }

    fn run(&self) -> Result<slip_model::verdict::ByOutcome, Refused> {
        let pre_groups = [&self.pre_group];
        let post_groups = [&self.post_group];
        let pre = Image { keys: &self.pre, groups: &pre_groups, counters: &self.pre_counters };
        let post = Image { keys: &self.post, groups: &post_groups, counters: &self.post_counters };
        by_outcome(&self.findings, &pre, &post)
    }
}

#[test]
fn s4_step5_waivable_findings_are_in_the_tier_with_their_census() {
    let b = Case::good().run().unwrap();
    assert_eq!(b.keys, 2);
    assert_eq!(
        b.waived,
        vec![
            Waived { cause: "substitution/diverged".into(), kind: "class".into(), keys: 2 },
            Waived { cause: "substitution/unaccounted".into(), kind: "class".into(), keys: 1 },
        ]
    );
    assert_eq!(
        b.templates,
        vec![
            WaivedTemplate { name: "map".into(), keys: 1 },
            WaivedTemplate { name: "vector".into(), keys: 1 },
        ]
    );
    assert_eq!(b.templates_more, 0);
}

#[test]
fn s4_step5_every_waivable_cause_is_waived() {
    for cause in outcome::WAIVABLE {
        let mut c = Case::good();
        c.post[1].causes = vec![cause.to_owned()];
        assert!(c.run().is_ok(), "{cause}");
    }
}

#[test]
fn s4_step5_the_census_is_deterministic_and_keeps_16_templates() {
    let mut c = Case::good();
    c.findings = (1..=20).map(|k| finding(FindingKind::DerivedIndeterminate, k)).collect();
    c.pre = Vec::new();
    c.post = (1..=20).map(|k| facts(k, &[UNACC], &format!("t{:02}", k % 18))).collect();
    let units: Vec<(u8, u8)> = (1..=20).map(|k| (k, k + 100)).collect();
    c.pre_group = group(&units);
    c.post_group = group(&units);
    let b = c.run().unwrap();
    assert_eq!(b.keys, 20);
    assert_eq!(b.templates.len(), 16);
    assert_eq!(b.templates_more, 2);
    // Keys descending, then name: t01 (keys 1, 19) and t02 (2, 20) have two.
    assert_eq!(b.templates[0], WaivedTemplate { name: "t01".into(), keys: 2 });
    assert_eq!(b.templates[1], WaivedTemplate { name: "t02".into(), keys: 2 });
    assert_eq!(b.templates[2], WaivedTemplate { name: "t00".into(), keys: 1 });
    assert_eq!(b.templates[15], WaivedTemplate { name: "t15".into(), keys: 1 });
    let mut again = c;
    again.findings.reverse();
    assert_eq!(again.run().unwrap(), b);
}

#[test]
fn s4_step5_no_finding_is_not_the_tier() {
    let mut c = Case::good();
    c.findings.clear();
    c.pre.clear();
    c.post.clear();
    assert_eq!(c.run(), Err(Refused::NoFinding));
}

#[test]
fn s4_step5_r1_refuses_a_finding_of_another_kind() {
    for kind in [
        FindingKind::Changed,
        FindingKind::Removed,
        FindingKind::Added,
        FindingKind::Indeterminate,
        FindingKind::DerivedChanged,
        FindingKind::DerivedOnlyPre,
        FindingKind::DerivedOnlyPost,
    ] {
        let mut c = Case::good();
        c.findings[1].kind = kind;
        let r = c.run().unwrap_err();
        assert_eq!(r, Refused::Finding(kind));
        assert_eq!(r.rule(), "r1");
    }
    let mut c = Case::good();
    c.findings[0].key = None;
    assert_eq!(c.run(), Err(Refused::NoKey));
}

#[test]
fn s4_step5_r2_refuses_a_key_that_is_not_only_a_substitution() {
    let mut c = Case::good();
    c.post[0].kinds = vec![KeyKind::Class, KeyKind::Substitution];
    assert_eq!(c.run().map_err(|r| r.rule()), Err("r2"));
    let mut c = Case::good();
    c.pre[1].kinds = vec![KeyKind::Operands];
    assert_eq!(c.run().map_err(|r| r.rule()), Err("r2"));
    let mut c = Case::good();
    c.post[1].subst_kind.clear();
    assert_eq!(c.run().map_err(|r| r.rule()), Err("r2"));
}

#[test]
fn s4_step5_r3_never_waives_a_reader_failure_a_missing_account_or_an_outcome() {
    for cause in [
        "error",
        "collision",
        "unsupported kiln/spec-row-miss",
        "unsupported substitution/row-miss",
        "unaccounted substitution/no-account",
        "unaccounted substitution/outcome",
        "unaccounted substitution/row-unresolved",
        "unaccounted substitution/folded",
        "pending stmt",
    ] {
        for post in [false, true] {
            let mut c = Case::good();
            let side = if post { &mut c.post } else { &mut c.pre };
            side[0].causes.push(cause.to_owned());
            assert_eq!(
                c.run(),
                Err(Refused::Cause { key: d(1), post, cause: cause.to_owned() }),
                "{cause}"
            );
        }
    }
}

#[test]
fn s4_step5_r4_refuses_units_that_differ_or_are_on_one_side() {
    // A different digest.
    let mut c = Case::good();
    c.post_group = group(&[(1, 11), (2, 20), (3, 30)]);
    assert_eq!(c.run(), Err(Refused::Units { key: d(1) }));
    // On one side only.
    let mut c = Case::good();
    c.post_group = group(&[(2, 20), (3, 30)]);
    assert_eq!(c.run(), Err(Refused::Units { key: d(1) }));
    // One more unit on one side.
    let mut c = Case::good();
    c.post_group = group(&[(1, 10), (1, 12), (2, 20), (3, 30)]);
    assert_eq!(c.run(), Err(Refused::Units { key: d(1) }));
    // Other flags.
    let mut c = Case::good();
    c.post_group.units.as_mut().unwrap()[0].flags = 0;
    assert_eq!(c.run().map_err(|r| r.rule()), Err("r4"));
    // A group without its unit list cannot be read.
    let mut c = Case::good();
    c.pre_group.units = None;
    assert_eq!(c.run().map_err(|r| r.rule()), Err("r4"));
    // On neither side: nothing to compare is not equal units.
    let mut c = Case::good();
    c.pre_group = group(&[(3, 30)]);
    c.post_group = group(&[(3, 30)]);
    assert_eq!(c.run(), Err(Refused::Units { key: d(1) }));
}

#[test]
fn s4_step5_r5_needs_whole_tables_and_held_instantiations() {
    let mut c = Case::good();
    c.post_counters = counters(1);
    assert_eq!(
        c.run(),
        Err(Refused::Precondition { post: true, counter: "digest.instantiated.unheld" })
    );
    let mut c = Case::good();
    c.pre_counters.retain(|k| k.name != "digest.operands.names.unclaimed");
    assert_eq!(
        c.run(),
        Err(Refused::Precondition { post: false, counter: "digest.operands.names.unclaimed" })
    );
    for cause in [
        "unaccounted substitution/off",
        "unaccounted substitution/prefix-keys",
        "unaccounted substitution/module-keys",
        "unaccounted substitution/module-keys-left-out",
        "unaccounted substitution/incomplete",
        "unaccounted substitution/local",
        "unaccounted substitution/kind",
    ] {
        let mut c = Case::good();
        c.pre[0].causes = vec![cause.to_owned()];
        assert_eq!(c.run(), Err(Refused::NotWhole { post: false, cause: cause.to_owned() }));
        assert_eq!(c.run().unwrap_err().rule(), "r5");
    }
}

#[test]
fn s4_step5_inputs_that_do_not_belong_together_are_refused() {
    // A finding whose key no walk has as indeterminate.
    let mut c = Case::good();
    c.findings.push(finding(FindingKind::DerivedIndeterminate, 3));
    assert_eq!(c.run(), Err(Refused::Inconsistent { key: d(3) }));
    // An indeterminate key with no finding.
    let mut c = Case::good();
    c.findings.pop();
    assert_eq!(c.run(), Err(Refused::Inconsistent { key: d(2) }));
    // Two findings of one key.
    let mut c = Case::good();
    c.findings.push(finding(FindingKind::DerivedIndeterminate, 1));
    assert_eq!(c.run().map_err(|r| r.rule()), Err("inputs"));
}

/// Stage 2 of the design (a frame class on Kiln's spec-row miss) waits for
/// a Kiln record. Until it lands, a key Kiln's spec-row miss leaves
/// indeterminate keeps its observer out of the tier, whether the miss is on
/// the operand unit (kind 35, R2) or reaches a substitution's causes (R3).
/// When the record lands, this test changes with the rule.
#[test]
fn s8_known_limit_spec_row_miss_keeps_the_observer_out_until_stage_2() {
    let mut c = Case::good();
    c.post[0].kinds = vec![KeyKind::Operands];
    c.post[0].causes = vec!["unsupported kiln/spec-row-miss".to_owned()];
    c.pre[0] = c.post[0].clone();
    assert_eq!(c.run(), Err(Refused::Kind { key: d(1) }));
    let mut c = Case::good();
    c.post[0].causes = vec!["unsupported kiln/spec-row-miss".to_owned()];
    assert_eq!(c.run().map_err(|r| r.rule()), Err("r3"));
}
