//! The `verified-by-outcome` tier, `spec/verify.md` §4 step 5 (WP-342,
//! WP-350): a positive census and a negative for each of R1 to R5,
//! including the causes that are never waived (a reader failure, a key
//! with no account, a disallowed outcome, Kiln's spec-row miss in the gate
//! class), and stage 2: an operand unit whose only cause is Kiln's
//! spec-row miss in a discarded substitution.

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
/// Kiln's spec-row miss, every miss of the unit in a discarded
/// substitution (the waivable class) and in any other frame (the gate).
const MISS_DISCARDED: &str = "unaccounted kiln/spec-row-miss";
const MISS_GATE: &str = "unsupported kiln/spec-row-miss";

/// An operand unit's key as the walk gives it (WP-350).
fn operand_facts(key: u8, causes: &[&str], entity: &str) -> KeyFacts {
    KeyFacts {
        kinds: vec![KeyKind::Operands],
        subst_kind: outcome::OPERANDS.to_owned(),
        ..facts(key, causes, entity)
    }
}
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
    /// Pairs step 2r accepted.
    relaxed: usize,
    /// Each image's keys whose every unit is a using-directive or a
    /// namespace alias (WP-250).
    pre_nominations: Vec<(Digest, KeyKind)>,
    post_nominations: Vec<(Digest, KeyKind)>,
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
            relaxed: 0,
            pre_nominations: Vec::new(),
            post_nominations: Vec::new(),
        }
    }

    /// Stage 2: key 1 is an operand unit whose only cause, in both
    /// images, is Kiln's spec-row miss in a discarded substitution.
    fn operands() -> Self {
        let mut c = Case::good();
        let op = operand_facts(1, &[MISS_DISCARDED], "f<int>");
        c.pre[0] = op.clone();
        c.post[0] = op;
        c
    }

    fn run(&self) -> Result<slip_model::verdict::ByOutcome, Refused> {
        let pre_groups = [&self.pre_group];
        let post_groups = [&self.post_group];
        let pre = Image {
            keys: &self.pre,
            groups: &pre_groups,
            counters: &self.pre_counters,
            nominations: &self.pre_nominations,
        };
        let post = Image {
            keys: &self.post,
            groups: &post_groups,
            counters: &self.post_counters,
            nominations: &self.post_nominations,
        };
        by_outcome(&self.findings, &pre, &post, self.relaxed)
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

#[test]
fn s4_step5_stage2_an_operand_units_discarded_miss_is_waived() {
    let b = Case::operands().run().unwrap();
    assert_eq!(b.keys, 2);
    assert_eq!(
        b.waived,
        vec![
            Waived { cause: "kiln/spec-row-miss".into(), kind: "operands".into(), keys: 1 },
            Waived { cause: "substitution/diverged".into(), kind: "class".into(), keys: 1 },
        ]
    );
    assert_eq!(
        b.templates,
        vec![
            WaivedTemplate { name: "f<int>".into(), keys: 1 },
            WaivedTemplate { name: "map".into(), keys: 1 },
        ]
    );
    assert_eq!(outcome::WAIVABLE_OPERANDS, [MISS_DISCARDED]);
    // Alone: an observer whose only finding is the operand unit.
    let mut c = Case::operands();
    c.findings.pop();
    c.pre.pop();
    c.post.pop();
    assert_eq!(c.run().map(|b| b.keys), Ok(1));
}

/// The gate class of Kiln's spec-row miss (a real instantiation, the
/// fail-closed `Unknown`, a key-less frame, a repeat of a committed key,
/// or one such miss among discarded ones: the walk gives the unit the
/// gate class then) keeps the observer out, through R2 when it is the
/// operand unit's only miss cause and through R3 beside a waivable one.
#[test]
fn s4_step5_stage2_the_gate_class_of_a_miss_is_never_waived() {
    for post in [false, true] {
        let mut c = Case::operands();
        let side = if post { &mut c.post } else { &mut c.pre };
        side[0].causes = vec![MISS_GATE.to_owned()];
        assert_eq!(c.run(), Err(Refused::Kind { key: d(1) }), "post {post}");
        let mut c = Case::operands();
        let side = if post { &mut c.post } else { &mut c.pre };
        side[0].causes.push(MISS_GATE.to_owned());
        assert_eq!(
            c.run(),
            Err(Refused::Cause { key: d(1), post, cause: MISS_GATE.to_owned() }),
            "post {post}"
        );
    }
    // On a substitution key the gate class is a reader-side cause (R3).
    let mut c = Case::good();
    c.post[0].causes = vec![MISS_GATE.to_owned()];
    assert_eq!(c.run().map_err(|r| r.rule()), Err("r3"));
}

/// Stage 2 waives the miss and nothing else on an operand unit: any other
/// cause beside it is refused (R3), an operand unit without the waivable
/// miss stays out (R2), and the waivable miss is not W1 for a
/// substitution, nor for a key of another kind.
#[test]
fn s4_step5_stage2_waives_only_the_miss_and_only_on_an_operand_unit() {
    for cause in [
        "unsupported operands/dependent-body",
        "unaccounted key/cycle",
        "undeclared_local",
        "collision",
        UNACC,
        DIVERGED,
    ] {
        let mut c = Case::operands();
        c.post[0].causes.push(cause.to_owned());
        assert_eq!(
            c.run(),
            Err(Refused::Cause { key: d(1), post: true, cause: cause.to_owned() }),
            "{cause}"
        );
        // Without the miss, the operand unit is not the tier's (R2).
        let mut c = Case::operands();
        c.post[0].causes = vec![cause.to_owned()];
        assert_eq!(c.run(), Err(Refused::Kind { key: d(1) }), "{cause}");
    }
    // The waivable miss on a substitution key is not W1.
    let mut c = Case::good();
    c.post[0].causes = vec![MISS_DISCARDED.to_owned()];
    assert_eq!(
        c.run(),
        Err(Refused::Cause { key: d(1), post: true, cause: MISS_DISCARDED.to_owned() })
    );
    // On a key of another kind, or of an operand unit and another kind, or
    // without the operand word, it is refused at R2.
    for kinds in [
        vec![KeyKind::Order],
        vec![KeyKind::Class],
        vec![KeyKind::Substitution, KeyKind::Operands],
        vec![KeyKind::Class, KeyKind::Operands],
    ] {
        let mut c = Case::operands();
        c.post[0].kinds = kinds.clone();
        assert_eq!(c.run(), Err(Refused::Kind { key: d(1) }), "{kinds:?}");
    }
    let mut c = Case::operands();
    c.pre[0].subst_kind = "class".to_owned();
    assert_eq!(c.run(), Err(Refused::Kind { key: d(1) }));
    let mut c = Case::operands();
    c.pre[0].subst_kind.clear();
    assert_eq!(c.run(), Err(Refused::Kind { key: d(1) }));
}

/// The rest of the rules hold for an operand unit as for a substitution:
/// R4 (its units differ or are on one side), R5 and R1.
#[test]
fn s4_step5_stage2_an_operand_unit_is_still_held_to_r1_r4_r5() {
    let mut c = Case::operands();
    c.post_group = group(&[(1, 11), (2, 20), (3, 30)]);
    assert_eq!(c.run(), Err(Refused::Units { key: d(1) }));
    let mut c = Case::operands();
    c.post_group = group(&[(2, 20), (3, 30)]);
    assert_eq!(c.run(), Err(Refused::Units { key: d(1) }));
    let mut c = Case::operands();
    c.pre_counters = counters(1);
    assert_eq!(c.run().map_err(|r| r.rule()), Err("r5"));
    let mut c = Case::operands();
    c.findings[0].kind = FindingKind::Changed;
    assert_eq!(c.run(), Err(Refused::Finding(FindingKind::Changed)));
}

/// Design note §4.5: no miss is waived in an observer with a pair step 2r
/// accepted (step 2r reads rows a miss may lack). A substitution's W1
/// causes are still waived beside one.
#[test]
fn s4_step5_stage2_no_miss_is_waived_beside_a_relaxed_pair() {
    let mut c = Case::operands();
    c.relaxed = 1;
    assert_eq!(c.run(), Err(Refused::Relaxed { key: d(1) }));
    assert_eq!(c.run().unwrap_err().rule(), "r2");
    let mut c = Case::good();
    c.relaxed = 1;
    assert!(c.run().is_ok());
}

/// WP-250: a using-directive replaced by another (removed on one side,
/// added on the other) beside waivable keys is waived as a nomination: the
/// census row `nomination using_directive` counts both, and `keys` is every
/// finding.
#[test]
fn wp250_a_directive_difference_beside_waivable_keys_is_waived_as_a_nomination() {
    let mut c = Case::good();
    c.findings.push(finding(FindingKind::Removed, 7));
    c.findings.push(finding(FindingKind::Added, 8));
    c.pre_nominations = vec![(d(7), KeyKind::UsingDirective)];
    c.post_nominations = vec![(d(8), KeyKind::UsingDirective)];
    let b = c.run().unwrap();
    assert_eq!(b.keys, 4);
    let row = b.waived.iter().find(|w| w.cause == outcome::NOMINATION).unwrap();
    assert_eq!((row.kind.as_str(), row.keys), ("using_directive", 2));
    assert_eq!(outcome::nominations(&c.findings, &c.pre_nominations, &c.post_nominations), 2);
}

/// WP-250: a namespace alias that names another namespace (changed, an
/// alias in both images) is a nomination; with no other finding the census
/// is that row alone and no template is named.
#[test]
fn wp250_a_changed_alias_alone_is_waived_without_a_template() {
    let mut c = Case::good();
    c.findings = vec![finding(FindingKind::Changed, 9)];
    c.pre = Vec::new();
    c.post = Vec::new();
    c.pre_nominations = vec![(d(9), KeyKind::NamespaceAlias)];
    c.post_nominations = vec![(d(9), KeyKind::NamespaceAlias)];
    let b = c.run().unwrap();
    assert_eq!(b.keys, 1);
    assert!(b.templates.is_empty(), "{b:?}");
    assert_eq!(b.waived.len(), 1);
    assert_eq!(b.waived[0].kind, "namespace_alias");
}

/// WP-250: a nomination is waived only on its own key. A `changed` finding
/// on a key that is a nomination in one image only, a removed key that is
/// no nomination, or a nomination beside a determinate change is refused
/// by R1 as before.
#[test]
fn wp250_r1_refuses_a_difference_that_is_not_a_nomination_alone() {
    // Changed, a nomination before and something else after.
    let mut c = Case::good();
    c.findings.push(finding(FindingKind::Changed, 9));
    c.pre_nominations = vec![(d(9), KeyKind::NamespaceAlias)];
    assert_eq!(c.run(), Err(Refused::Finding(FindingKind::Changed)));
    assert_eq!(outcome::nominations(&c.findings, &c.pre_nominations, &c.post_nominations), 0);
    // Removed, but the key is no nomination.
    let mut c = Case::good();
    c.findings.push(finding(FindingKind::Removed, 7));
    assert_eq!(c.run(), Err(Refused::Finding(FindingKind::Removed)));
    // A nomination beside a changed outcome: the change still refuses.
    let mut c = Case::good();
    c.findings.push(finding(FindingKind::Removed, 7));
    c.findings.push(finding(FindingKind::Changed, 3));
    c.pre_nominations = vec![(d(7), KeyKind::UsingDirective)];
    assert_eq!(c.run(), Err(Refused::Finding(FindingKind::Changed)));
    assert_eq!(outcome::nominations(&c.findings, &c.pre_nominations, &c.post_nominations), 1);
}
