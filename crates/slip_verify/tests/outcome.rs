//! The `verified-by-outcome` tier, `spec/verify.md` §4 step 5 (WP-342,
//! WP-350): a positive census and a negative for each of R1 to R5,
//! including the causes that are never waived (a reader failure, a key
//! with no account, a disallowed outcome, Kiln's spec-row miss in the gate
//! class), and stage 2: an operand unit whose only cause is Kiln's
//! spec-row miss in a discarded substitution.

use slip_model::digests::{Group, GroupClass, Unit};
use slip_model::keys::KeyKind;
use slip_model::verdict::{Finding, FindingKind, NotWaived, Waived, WaivedTemplate};
use slip_model::{Counter, Digest};
use slip_verify::compare::AssertionPair;
use slip_verify::outcome::{self, Image, KeyFacts, Refused, by_outcome, finding_cause, not_waived};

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
        pending_defaults: vec![],
        kinds: vec![KeyKind::Substitution],
        causes: causes.iter().map(|c| (*c).to_owned()).collect(),
        subst_kind: "class".to_owned(),
        template: template.to_owned(),
        choices: vec![Some(1)],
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
    /// Step 3's one-sided indeterminate failed attempts whose decision
    /// holds (WP-299), ascending.
    attempts: Vec<Digest>,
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
            attempts: Vec::new(),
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
        let pre = Image { keys: &self.pre, groups: &pre_groups, counters: &self.pre_counters };
        let post = Image { keys: &self.post, groups: &post_groups, counters: &self.post_counters };
        by_outcome(&self.findings, &pre, &post, self.relaxed, &self.attempts)
    }

    /// WP-794: how many equal undecided rows the case has, if nothing else
    /// speaks against its observer.
    fn equal_undecided(&self, pairs: &[slip_model::verdict::ClearedNomination]) -> Option<u64> {
        let (a, b) = ([&self.pre_group], [&self.post_group]);
        let pre = Image { keys: &self.pre, groups: &a, counters: &self.pre_counters };
        let post = Image { keys: &self.post, groups: &b, counters: &self.post_counters };
        let undecided = outcome::undecided(&self.findings, &pre, &post, pairs, &[], &[])?;
        undecided.differing.is_empty().then_some(undecided.equal)
    }

    /// What each rule did not waive (§4 step 5 "What was not waived").
    fn not_waived(&self) -> Vec<NotWaived> {
        let pre_groups = [&self.pre_group];
        let post_groups = [&self.post_group];
        let pre = Image { keys: &self.pre, groups: &pre_groups, counters: &self.pre_counters };
        let post = Image { keys: &self.post, groups: &post_groups, counters: &self.post_counters };
        not_waived(&self.findings, &pre, &post, self.relaxed, &self.attempts)
    }
}

/// One census entry.
fn nw(rule: &str, cause: &str, kind: &str, keys: u64) -> NotWaived {
    NotWaived { rule: rule.to_owned(), cause: cause.to_owned(), kind: kind.to_owned(), keys }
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

/// `spec/model.md` §8, section 49: a name of at most 4,096 bytes is stored as it
/// is. A longer one ends in a digest of the whole name.
#[test]
fn wp1042_only_a_template_name_over_the_limit_is_cut_and_marked() {
    for name in ["", "kit::Head_base", &"H".repeat(4095), &"H".repeat(4096)] {
        assert_eq!(outcome::clip_template(name), name);
    }
    let (at, wide) = ("H".repeat(4097), "é".repeat(2049));
    // `é` has two bytes, and the 4,078 bytes before the mark end between two.
    for (name, kept) in [(&at, 4078), (&wide, 4078), (&format!("H{wide}"), 4077)] {
        let stored = outcome::clip_template(name);
        let digest = slip_model::hash::content_digest(name.as_bytes()).to_string();
        assert_eq!(stored, format!("{} #{}", &name[..kept], &digest[..16]));
        assert!(stored.len() <= 4096, "{}", stored.len());
    }
}

#[test]
fn wp1042_two_long_templates_with_one_beginning_are_two_rows() {
    let long = "H".repeat(4200);
    let names = [format!("{long}_a"), format!("{long}_b")];
    let mut c = Case::good();
    for keys in [&mut c.pre, &mut c.post] {
        for (key, name) in keys.iter_mut().zip(&names) {
            key.template.clone_from(name);
        }
    }
    let rows = |c: &Case| c.run().unwrap().templates;
    let mut want = names.each_ref().map(|name| outcome::clip_template(name));
    want.sort();
    assert_eq!(rows(&c), want.map(|name| WaivedTemplate { name, keys: 1 }));
    // One name is one row, however long it is.
    for keys in [&mut c.pre, &mut c.post] {
        keys[1].template.clone_from(&names[0]);
    }
    let name = outcome::clip_template(&names[0]);
    assert_eq!(rows(&c), [WaivedTemplate { name, keys: 2 }]);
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
        LOOKUP_INCOMPLETE,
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

/// WP-250: a difference on a using-directive or namespace alias key, by
/// Kiln's key kind, is counted (`verify.findings.nominations`). Counting alone never
/// waives one: `revisit7/s2-using-directive` changes meaning through one with no
/// other finding in the unit.
#[test]
fn wp250_nomination_differences_are_counted_by_key_kind() {
    let pre = [(d(1), KeyKind::UsingDirective), (d(3), KeyKind::NamespaceAlias)];
    let post = [(d(2), KeyKind::UsingDirective), (d(3), KeyKind::NamespaceAlias)];
    let findings = [
        finding(FindingKind::Removed, 1),
        finding(FindingKind::Added, 2),
        finding(FindingKind::Changed, 3),
        // A key the other image holds is no nomination for this kind.
        finding(FindingKind::Added, 1),
        finding(FindingKind::Removed, 2),
        // Not a nomination key, and not a direct kind.
        finding(FindingKind::Changed, 9),
        finding(FindingKind::DerivedIndeterminate, 1),
    ];
    assert_eq!(outcome::nominations(&findings, &pre, &post), 3);
    // A changed key that is a nomination in one image only is not counted.
    let alias_gone = [(d(3), KeyKind::UsingDirective)];
    assert_eq!(outcome::nominations(&[finding(FindingKind::Changed, 3)], &pre, &alias_gone), 0);
}

/// WP-255: a dropped nomination is one directive whose key changed with its
/// reading: a removed pre-image directive and an added post-image one of the same
/// scope and nominee, paired one to one. A removed and added directive whose
/// nominee changed (`revisit7/s2`, `s5`, `s8`), an added one with no removed
/// counterpart or whose reading is whole, and a namespace alias (`s3`, `s6`,
/// `s9`) are not dropped nominations.
#[test]
fn wp255_dropped_directives_pair_by_scope_and_nominee() {
    let pre = [
        (d(1), KeyKind::UsingDirective),
        (d(3), KeyKind::NamespaceAlias),
        (d(4), KeyKind::UsingDirective),
        (d(5), KeyKind::UsingDirective),
        (d(9), KeyKind::UsingDirective),
    ];
    let post = [
        (d(2), KeyKind::UsingDirective),
        (d(3), KeyKind::NamespaceAlias),
        (d(4), KeyKind::UsingDirective),
        (d(6), KeyKind::UsingDirective),
        (d(7), KeyKind::UsingDirective),
        (d(8), KeyKind::UsingDirective),
    ];
    let nominee = |k: u8, n: &str| (d(k), format!("\0{n}"));
    // 1 -> 2: `legacy`, dropped. 5 -> 6: `acme::detail::v2` -> `acme::v2` (s2).
    // 7: `legacy`, added with no removed counterpart left. 8: whole reading.
    // 9: removed, no added counterpart.
    let pre_nominees = [nominee(1, "legacy"), nominee(5, "acme::detail::v2"), nominee(9, "x")];
    let post_nominees =
        [nominee(2, "legacy"), nominee(6, "acme::v2"), nominee(7, "legacy"), nominee(8, "x")];
    let findings = [
        finding(FindingKind::Removed, 1),
        finding(FindingKind::Added, 2),
        finding(FindingKind::Changed, 3),
        finding(FindingKind::Changed, 4),
        finding(FindingKind::DerivedChanged, 4),
        finding(FindingKind::Removed, 5),
        finding(FindingKind::Added, 6),
        finding(FindingKind::Added, 7),
        finding(FindingKind::Added, 8),
        finding(FindingKind::Removed, 9),
    ];
    let answered = |k: Digest| k != d(8);
    let got = outcome::dropped_directives(
        &findings,
        (&pre, &pre_nominees),
        (&post, &post_nominees),
        answered,
    );
    assert_eq!(got, [(d(2), 2), (d(4), 1)]);
    // Unanswered (a whole reading): not a dropped nomination.
    let none = outcome::dropped_directives(
        &findings,
        (&pre, &pre_nominees),
        (&post, &post_nominees),
        |_| false,
    );
    assert!(none.is_empty(), "{none:?}");
}

/// WP-279, §4 step 5 "Causes": a finding's cause is the first cause the
/// post-image's walk records for its key, else the pre-image's; none when
/// neither walk has the key. Kills a mutant that prefers the pre-image or
/// reads another than the first cause.
#[test]
fn wp279_a_finding_cause_is_the_post_walks_first_cause_else_the_pres() {
    let c = Case::good();
    // Key 1: pre [UNACC], post [UNACC, DIVERGED].
    let mut post = c.post.clone();
    post[0].causes = vec![DIVERGED.to_owned(), UNACC.to_owned()];
    assert_eq!(finding_cause(&d(1), &c.pre, &post), Some(DIVERGED));
    // Only the pre-image's walk has the key.
    assert_eq!(finding_cause(&d(1), &c.pre, &post[1..]), Some(UNACC));
    // Only the post-image's.
    assert_eq!(finding_cause(&d(1), &c.pre[1..], &post), Some(DIVERGED));
    // Neither: no cause (inputs that disagree).
    assert_eq!(finding_cause(&d(3), &c.pre, &post), None);
    // A walk that records no cause gives none, and the other image is not
    // read in its place.
    post[0].causes.clear();
    assert_eq!(finding_cause(&d(1), &c.pre, &post), None);
}

/// WP-279: the census is empty exactly when the tier waives the findings,
/// and names the rule the tier refuses by in every refusal case.
#[test]
fn wp279_not_waived_is_empty_exactly_when_the_tier_waives() {
    assert_eq!(Case::good().not_waived(), Vec::new());
    assert_eq!(Case::operands().not_waived(), Vec::new());
    let mut cases = Vec::new();
    let mut c = Case::good();
    c.findings[1].kind = FindingKind::Changed;
    cases.push(c);
    let mut c = Case::good();
    c.findings[0].key = None;
    cases.push(c);
    let mut c = Case::good();
    c.post[0].kinds = vec![KeyKind::Class, KeyKind::Substitution];
    cases.push(c);
    let mut c = Case::operands();
    c.relaxed = 1;
    cases.push(c);
    let mut c = Case::good();
    c.post[0].causes.push("collision".to_owned());
    cases.push(c);
    let mut c = Case::good();
    c.post_group = group(&[(1, 11), (2, 20), (3, 30)]);
    cases.push(c);
    let mut c = Case::good();
    c.post_counters = counters(1);
    cases.push(c);
    let mut c = Case::good();
    c.pre[0].causes = vec!["unaccounted substitution/off".to_owned()];
    cases.push(c);
    let mut c = Case::good();
    c.findings.push(finding(FindingKind::DerivedIndeterminate, 3));
    cases.push(c);
    let mut c = Case::good();
    c.findings.pop();
    cases.push(c);
    let mut c = Case::good();
    c.findings.push(finding(FindingKind::DerivedIndeterminate, 1));
    cases.push(c);
    for c in cases {
        let rule = c.run().unwrap_err().rule();
        let n = c.not_waived();
        assert!(n.iter().any(|e| e.rule == rule), "{rule}: {n:?}");
        assert!(n.iter().all(|e| e.keys > 0), "{n:?}");
        assert!(n.windows(2).all(|w| w[0] < w[1]), "{n:?}");
    }
    // No finding: nothing to census.
    let mut c = Case::good();
    c.findings.clear();
    c.pre.clear();
    c.post.clear();
    assert_eq!(c.not_waived(), Vec::new());
}

/// WP-279: each rule's entry names the cause and what it sits on.
#[test]
fn wp279_not_waived_names_the_cause_each_rule_did_not_waive() {
    // R1: a finding of another kind, under its key's walk cause; without
    // a key, under `no_key`.
    let mut c = Case::good();
    c.findings[1].kind = FindingKind::DerivedChanged;
    assert_eq!(c.not_waived(), vec![nw("r1", DIVERGED, "derived_changed", 1)]);
    // Without a key, the walks' key 1 has no finding either.
    let mut c = Case::good();
    c.findings[0].key = None;
    assert_eq!(
        c.not_waived(),
        vec![
            nw("inputs", outcome::NO_FINDING, "post", 1),
            nw("inputs", outcome::NO_FINDING, "pre", 1),
            nw("r1", outcome::NO_KEY, "derived_indeterminate", 1),
        ]
    );
    // R2: the refused image's first cause, under its key kinds.
    let mut c = Case::good();
    c.post[0].kinds = vec![KeyKind::Class, KeyKind::Substitution];
    let kinds = format!("{}+{}", KeyKind::Class.name(), KeyKind::Substitution.name());
    assert_eq!(c.not_waived(), vec![nw("r2", UNACC, &kinds, 1)]);
    // R2: an operand unit's miss beside a relaxed pair.
    let mut c = Case::operands();
    c.relaxed = 1;
    assert_eq!(c.not_waived(), vec![nw("r2", MISS_DISCARDED, outcome::BESIDE_RELAXED, 1)]);
    // R3: every cause R3 does not waive, in either image (here one in
    // each), with Kiln's key kind word; the key once under each.
    let mut c = Case::good();
    c.pre[0].causes.push("unaccounted spelling/decltype".to_owned());
    c.post[0].causes.push("unaccounted spelling/converted-argument".to_owned());
    c.pre[0].subst_kind = "alias".to_owned();
    c.post[0].subst_kind = "alias".to_owned();
    assert_eq!(
        c.not_waived(),
        vec![
            nw("r3", "unaccounted spelling/converted-argument", "alias", 1),
            nw("r3", "unaccounted spelling/decltype", "alias", 1),
        ]
    );
    // R4: the key's first cause.
    let mut c = Case::good();
    c.post_group = group(&[(1, 10), (2, 21), (3, 30)]);
    assert_eq!(c.not_waived(), vec![nw("r4", DIVERGED, "class", 1)]);
    // R5: a counter and a sentinel, every finding under each.
    let mut c = Case::good();
    c.post_counters = counters(1);
    c.pre[1].causes = vec!["unaccounted substitution/off".to_owned()];
    assert_eq!(
        c.not_waived(),
        vec![
            nw("r3", "unaccounted substitution/off", "class", 1),
            nw("r5", "digest.instantiated.unheld", "post", 2),
            nw("r5", "unaccounted substitution/off", "pre", 2),
        ]
    );
    // A walk that records no cause, or no key kind, is named, not hidden.
    let mut c = Case::good();
    c.post_group = group(&[(1, 11), (2, 20), (3, 30)]);
    c.pre[0].causes.clear();
    c.post[0].causes.clear();
    assert_eq!(c.not_waived(), vec![nw("r4", outcome::NO_CAUSE, "class", 1)]);
    let mut c = Case::good();
    c.post[0].kinds.clear();
    assert_eq!(c.not_waived(), vec![nw("r2", UNACC, outcome::NO_KIND, 1)]);
    // The inputs: a key no walk has, a repeated key, a key with no finding.
    let mut c = Case::good();
    c.findings.push(finding(FindingKind::DerivedIndeterminate, 3));
    c.findings.push(finding(FindingKind::DerivedIndeterminate, 1));
    c.post.remove(1);
    c.pre.remove(1);
    c.findings.remove(1);
    c.pre.push(facts(4, &[UNACC], "set"));
    assert_eq!(
        c.not_waived(),
        vec![
            nw("inputs", outcome::DUPLICATE_KEY, "derived_indeterminate", 1),
            nw("inputs", outcome::NO_FINDING, "pre", 1),
            nw("inputs", outcome::NO_WALK, "derived_indeterminate", 1),
        ]
    );
}

/// WP-279: every rule is read, not only the first that fails: one
/// observer's findings each count under their own rule.
#[test]
fn wp279_not_waived_reads_every_rule() {
    let mut c = Case::good();
    for k in 3..=5 {
        c.findings.push(finding(FindingKind::DerivedIndeterminate, k));
        c.pre.push(facts(k, &[UNACC], "t"));
        c.post.push(facts(k, &[UNACC], "t"));
    }
    c.pre_group = group(&[(1, 10), (2, 20), (3, 30), (4, 40), (5, 50)]);
    c.post_group = group(&[(1, 10), (2, 20), (3, 30), (4, 40), (5, 51)]);
    c.findings[0].kind = FindingKind::Changed; // key 1: R1
    c.post[1].kinds = vec![KeyKind::Class]; // key 2: R2
    c.post[2].causes.push("error".to_owned()); // key 3: R3
    // key 4 is waivable; key 5: R4.
    c.post_counters = counters(2); // R5
    assert_eq!(c.run().unwrap_err().rule(), "r5");
    assert_eq!(
        c.not_waived(),
        vec![
            nw("r1", UNACC, "changed", 1),
            nw("r2", DIVERGED, KeyKind::Class.name(), 1),
            nw("r3", "error", "class", 1),
            nw("r4", UNACC, "class", 1),
            nw("r5", "digest.instantiated.unheld", "post", 5),
        ]
    );
}

/// R2 refuses the PRE image only (its key has a class unit); the post
/// image's first cause is another. The census names the refused image's
/// first cause, as the spec says, not the shown (post) image's.
#[test]
fn wp279_r2_names_the_refused_images_first_cause() {
    let mut c = Case::good();
    c.pre[0].kinds = vec![KeyKind::Class];
    c.pre[0].causes = vec![DIVERGED.to_owned()];
    c.post[0].causes = vec![UNACC.to_owned()];
    assert_eq!(c.run().unwrap_err().rule(), "r2");
    assert_eq!(c.not_waived(), vec![nw("r2", DIVERGED, KeyKind::Class.name(), 1)]);
}

/// WP-299: key 1 is a failed deduction attempt that Kiln's account
/// leaves indeterminate, in the pre-image only (flag bits 0 and 3); key 2
/// is as in [`Case::good`]. The comparison's attempt decision holds of
/// key 1 (`attempts`).
fn lost_attempt_case() -> Case {
    let mut c = Case::good();
    c.pre[0] = KeyFacts { subst_kind: "deduction".to_owned(), ..facts(1, &[UNACC], "operator<<") };
    c.post.remove(0);
    c.pre_group.units.as_mut().unwrap()[0].flags |= Unit::SUBSTITUTION_ATTEMPT;
    c.post_group = group(&[(2, 20), (3, 30)]);
    c.attempts = vec![d(1)];
    c
}

/// WP-299: R4 waives a key whose units are in one image only, each a
/// failed attempt, when the comparison's attempt decision holds of it.
#[test]
fn wp299_r4_waives_a_one_sided_attempt_the_decision_holds_of() {
    let b = lost_attempt_case().run().unwrap();
    assert_eq!(b.keys, 2);
    assert!(
        b.waived.contains(&Waived {
            cause: "substitution/unaccounted".into(),
            kind: "deduction".into(),
            keys: 1
        }),
        "{:?}",
        b.waived
    );
    assert_eq!(lost_attempt_case().not_waived(), Vec::new());
    // The mirror: in the post-image only.
    let mut c = lost_attempt_case();
    std::mem::swap(&mut c.pre_group, &mut c.post_group);
    std::mem::swap(&mut c.pre, &mut c.post);
    assert_eq!(c.run().map(|b| b.keys), Ok(2));
}

/// WP-299: without the decision (an empty list, or one without the key)
/// the one-sided attempt is refused at R4 as before.
#[test]
fn wp299_r4_refuses_a_one_sided_attempt_without_the_decision() {
    for attempts in [vec![], vec![d(2)]] {
        let mut c = lost_attempt_case();
        c.attempts = attempts;
        assert_eq!(c.run(), Err(Refused::Units { key: d(1) }));
        assert_eq!(c.not_waived(), vec![nw("r4", UNACC, "deduction", 1)]);
    }
}

/// WP-299: a listed key is still refused at R4 when one of its units is
/// no failed attempt, or when it has units in both images.
#[test]
fn wp299_r4_refuses_a_listed_key_that_is_no_one_sided_attempt() {
    // A unit without flag bit 3.
    let mut c = lost_attempt_case();
    c.pre_group.units.as_mut().unwrap()[0].flags = Unit::INDETERMINATE;
    assert_eq!(c.run(), Err(Refused::Units { key: d(1) }));
    // A second unit of the key, no attempt, beside the attempt.
    let mut c = lost_attempt_case();
    c.pre_group = group(&[(1, 10), (1, 11), (2, 20), (3, 30)]);
    c.pre_group.units.as_mut().unwrap()[0].flags |= Unit::SUBSTITUTION_ATTEMPT;
    assert_eq!(c.run(), Err(Refused::Units { key: d(1) }));
    // In both images, with differing digests.
    let mut c = lost_attempt_case();
    c.post_group = group(&[(1, 11), (2, 20), (3, 30)]);
    c.post_group.units.as_mut().unwrap()[0].flags |= Unit::SUBSTITUTION_ATTEMPT;
    c.post.insert(0, c.pre[0].clone());
    assert_eq!(c.run(), Err(Refused::Units { key: d(1) }));
    // A group without its unit list cannot be read.
    let mut c = lost_attempt_case();
    c.post_group.units = None;
    assert_eq!(c.run().map_err(|r| r.rule()), Err("r4"));
}

#[test]
fn wp492_clear_pair_preserves_preconditions_and_each_other_finding() {
    use slip_model::verdict::{ClearedNomination, DirectiveSite};
    let pair = ClearedNomination {
        removed: d(8),
        added: d(9),
        sites: vec![DirectiveSite { file: b"a.h".to_vec(), line: 1, column: 1 }],
    };
    let run = |c: &Case| {
        let pre = Image { keys: &c.pre, groups: &[&c.pre_group], counters: &c.pre_counters };
        let post = Image { keys: &c.post, groups: &[&c.post_group], counters: &c.post_counters };
        outcome::by_outcome_with_nominations(
            &c.findings,
            &pre,
            &post,
            0,
            &[],
            std::slice::from_ref(&pair),
        )
    };
    let mut c = Case::good();
    c.findings.extend([finding(FindingKind::Removed, 8), finding(FindingKind::Added, 9)]);
    let b = run(&c).unwrap();
    assert_eq!((b.keys, b.nominations.len(), b.templates.len()), (4, 1, 2));
    c.pre_counters = counters(1);
    assert_eq!(run(&c).unwrap_err().rule(), "r5");
    c.pre_counters = counters(0);
    c.post_group = group(&[(1, 10), (2, 21)]);
    assert_eq!(run(&c).unwrap_err().rule(), "r4");
    c.post_group = c.pre_group.clone();
    c.findings.push(finding(FindingKind::Changed, 10));
    assert_eq!(run(&c), Err(Refused::Finding(FindingKind::Changed)));
    c.findings.pop();
    c.findings.extend([finding(FindingKind::Removed, 10), finding(FindingKind::Added, 11)]);
    assert_eq!(run(&c), Err(Refused::Finding(FindingKind::Removed)));
    c.findings.truncate(3);
    assert_eq!(run(&c), Err(Refused::Inconsistent { key: d(9) }));
}

/// A cleared alias covers the one `changed` finding of its key, and no other finding.
#[test]
fn a_cleared_alias_covers_its_own_change_only() {
    use slip_model::verdict::{ClearedNomination, DirectiveSite};
    let cleared = |removed, added| ClearedNomination {
        removed: d(removed),
        added: d(added),
        sites: vec![DirectiveSite { file: b"a.h".to_vec(), line: 1, column: 1 }],
    };
    let run = |c: &Case, cleared: &[ClearedNomination]| {
        let pre = Image { keys: &c.pre, groups: &[&c.pre_group], counters: &c.pre_counters };
        let post = Image { keys: &c.post, groups: &[&c.post_group], counters: &c.post_counters };
        outcome::by_outcome_with_nominations(&c.findings, &pre, &post, 0, &[], cleared)
    };
    let of = |findings: &[(FindingKind, u8)]| {
        let mut c = Case::good();
        c.findings.extend(findings.iter().map(|&(kind, key)| finding(kind, key)));
        c
    };
    let (alias, pair) = (cleared(8, 8), cleared(9, 10));
    let sides = [(FindingKind::Removed, 9), (FindingKind::Added, 10)];
    let all = [(FindingKind::Changed, 8), sides[0], sides[1]];
    let b = run(&of(&all), &[alias.clone(), pair.clone()]).unwrap();
    let rows: Vec<_> = b.waived.iter().filter(|w| w.cause == "nomination/clear").collect();
    let rows: Vec<_> = rows.iter().map(|w| (w.kind.as_str(), w.keys)).collect();
    assert_eq!(rows, [("namespace_alias", 1), ("using_directive", 2)]);

    let alias = std::slice::from_ref(&alias);
    assert_eq!(run(&of(&all[..1]), alias).unwrap().nominations, alias);
    // Another change beside it, and the alias's key with another finding.
    let two = [(FindingKind::Changed, 8), (FindingKind::Changed, 11)];
    assert_eq!(run(&of(&two), alias), Err(Refused::Finding(FindingKind::Changed)));
    let removed = [(FindingKind::Removed, 8)];
    assert_eq!(run(&of(&removed), alias), Err(Refused::Finding(FindingKind::Removed)));
    // An alias that nothing reports.
    assert_eq!(run(&of(&[]), alias), Err(Refused::Inconsistent { key: d(8) }));
    // The same key cleared twice.
    let twice = [alias[0].clone(), alias[0].clone()];
    assert_eq!(run(&of(&all[..1]), &twice), Err(Refused::Inconsistent { key: d(8) }));
}

fn pending_default() -> Case {
    let mut c = Case::good();
    let mut k = facts(1, &["unaccounted ParamData/flags-default-arg-pending"], "f<int>");
    k.kinds = vec![KeyKind::Specialisation];
    k.pending_defaults = vec![1, 2];
    k.subst_kind = "default_argument".into();
    c.pre = vec![k.clone()];
    c.post = vec![k];
    c.findings = vec![finding(FindingKind::Indeterminate, 1)];
    c.pre_group = group(&[(1, 10)]);
    c.pre_group.class = GroupClass::Declared;
    c.post_group = c.pre_group.clone();
    c
}

#[test]
fn wp486_same_pending_positions_are_waived_and_counted() {
    let c = pending_default();
    let b = c.run().unwrap();
    assert_eq!(
        b.waived,
        [Waived {
            cause: "ParamData/flags-default-arg-pending".into(),
            kind: "default_argument".into(),
            keys: 1,
        }]
    );
    assert!(c.not_waived().is_empty());
}

fn still_refused(c: &Case) {
    assert!(c.run().is_err());
    assert!(!c.not_waived().is_empty());
}

#[test]
fn wp486_pending_kinds_must_be_equal_on_both_sides() {
    let mut c = pending_default();
    c.post[0].kinds = vec![KeyKind::Function];
    still_refused(&c);
}

#[test]
fn wp486_pending_kind_must_be_a_function_or_specialisation() {
    let mut c = pending_default();
    for k in [&mut c.pre[0], &mut c.post[0]] {
        k.kinds = vec![KeyKind::Substitution];
    }
    still_refused(&c);
}

#[test]
fn wp486_pending_subst_kind_must_be_default_argument() {
    let mut c = pending_default();
    for k in [&mut c.pre[0], &mut c.post[0]] {
        k.subst_kind = "class".into();
    }
    still_refused(&c);
}

#[test]
fn wp486_pending_positions_must_be_nonempty_on_both_sides() {
    let mut c = pending_default();
    for k in [&mut c.pre[0], &mut c.post[0]] {
        k.pending_defaults.clear();
    }
    still_refused(&c);
}

#[test]
fn wp486_equal_unit_bytes_never_excuse_missing_or_different_parameter_pairs() {
    for pre in [false, true] {
        for positions in [vec![], vec![1], vec![0, 2], vec![1, 2, 3]] {
            let mut c = pending_default();
            let side = if pre { &mut c.pre } else { &mut c.post };
            side[0].pending_defaults = positions;
            still_refused(&c);
        }
        let mut c = pending_default();
        if pre {
            c.pre.clear();
        } else {
            c.post.clear();
        }
        still_refused(&c);
    }
}

#[test]
fn wp486_pending_never_waives_a_second_cause_or_another_unit_change() {
    let mut c = pending_default();
    c.pre[0].causes.push(UNACC.into());
    still_refused(&c);
    let mut c = pending_default();
    c.post_group.units.as_mut().unwrap()[0].digest = d(123);
    still_refused(&c);
    let mut c = pending_default();
    c.post_group.units.as_mut().unwrap()[0].flags |= Unit::EMITTED;
    still_refused(&c);
    let mut c = pending_default();
    c.post_group.units = None;
    still_refused(&c);
    let mut c = pending_default();
    c.post_counters = counters(1);
    still_refused(&c);
    let mut c = pending_default();
    c.findings[0].kind = FindingKind::Changed;
    still_refused(&c);
    let mut c = pending_default();
    c.findings[0].kind = FindingKind::DerivedIndeterminate;
    still_refused(&c);
    let mut c = pending_default();
    c.pre[0].kinds.push(KeyKind::Alias);
    still_refused(&c);
}

/// An operand inherits its parent's cause, but has a different unit digest.
/// Use the real part key, with a deliberately uninformative display name.
fn with_operand(parent: Digest) -> Case {
    let mut c = pending_default();
    let key = slip_model::keys::Key::operands_of(parent).id();
    let mut op = operand_facts(2, &["unaccounted ParamData/flags-default-arg-pending"], "");
    op.key = key;
    c.pre.push(op);
    c.pre.sort_by_key(|k| k.key);
    c.post.clone_from(&c.pre);
    let mut f = finding(FindingKind::DerivedIndeterminate, 2);
    f.key = Some(key);
    c.findings.insert(0, f);
    let mut g = group(&[(1, 10), (2, 20)]);
    let units = g.units.as_mut().unwrap();
    units[1].key = key;
    units.sort_by_key(|u| u.key);
    c.pre_group = g.clone();
    c.post_group = g;
    c
}

#[test]
fn wp508_only_the_matched_owner_can_account_for_an_operand() {
    let c = with_operand(d(1));
    let b = c.run().unwrap();
    assert_eq!(b.keys, 2);
    assert_eq!(b.templates, [WaivedTemplate { name: "f<int>".into(), keys: 2 }]);
    assert!(c.not_waived().is_empty());

    // The same qualifying function is present, but this key belongs to
    // another declaration. Neither names nor finding order supply an edge.
    let c = with_operand(d(3));
    assert_eq!(c.run(), Err(Refused::Kind { key: slip_model::keys::Key::operands_of(d(3)).id() }));
    assert_eq!(
        c.not_waived(),
        [nw("r2", "unaccounted ParamData/flags-default-arg-pending", "operands", 1)]
    );
}

#[test]
fn wp508_derived_owner_keeps_both_unwaived_census_rows() {
    let mut c = with_operand(d(1));
    let owner = c.findings.iter_mut().find(|f| f.key == Some(d(1))).unwrap();
    owner.kind = FindingKind::DerivedIndeterminate;

    // R1 rejects this owner even though its pending positions match.
    // Its operand still needs a separate R2 entry in the census.
    assert_eq!(c.run(), Err(Refused::Finding(FindingKind::DerivedIndeterminate)));
    let pending = "unaccounted ParamData/flags-default-arg-pending";
    assert_eq!(
        c.not_waived(),
        [nw("r1", pending, "derived_indeterminate", 1), nw("r2", pending, "operands", 1)]
    );
}

#[test]
fn wp508_equal_units_need_the_owners_pending_pair_and_its_finding() {
    for pre in [true, false] {
        let mut c = with_operand(d(1));
        let side = if pre { &mut c.pre } else { &mut c.post };
        side.iter_mut().find(|k| k.key == d(1)).unwrap().pending_defaults.clear();
        still_refused(&c);
        assert!(c.not_waived().iter().any(|n| n.rule == "r2" && n.kind == "operands"));
    }
    let mut c = with_operand(d(1));
    c.findings.pop();
    still_refused(&c);
    assert!(c.not_waived().iter().any(|n| n.rule == "r2" && n.kind == "operands"));
}

#[test]
fn wp508_both_operand_units_must_be_present_exact_and_only_pending() {
    for pre in [true, false] {
        for change in 0..6 {
            let mut c = with_operand(d(1));
            let (facts, g) =
                if pre { (&mut c.pre, &mut c.pre_group) } else { (&mut c.post, &mut c.post_group) };
            let i = facts.iter().position(|k| k.key != d(1)).unwrap();
            let units = g.units.as_mut().unwrap();
            match change {
                0 => units[i].flags |= Unit::EMITTED,
                1 => {
                    units.remove(i);
                }
                2 => {
                    facts.remove(i);
                }
                3 => facts[i].causes.push(UNACC.into()),
                4 => facts[i].kinds.push(KeyKind::Function),
                _ => facts[i].subst_kind.clear(),
            }
            still_refused(&c);
            assert!(c.not_waived().iter().any(|n| n.rule == "r2"), "{pre} {change}");
        }
    }
}

/// R1 admits a clear pair and a matched pending default side by side.
/// Neither can stand for the other, nor for a finding of its own keys.
#[test]
fn wp492_clear_pair_and_pending_default_each_need_their_own_rule() {
    use slip_model::verdict::{ClearedNomination, DirectiveSite};
    let pair = ClearedNomination {
        removed: d(8),
        added: d(9),
        sites: vec![DirectiveSite { file: b"a.h".to_vec(), line: 1, column: 1 }],
    };
    let sides = |c: &Case, pairs: &[ClearedNomination]| {
        let (pre, post) = ([&c.pre_group], [&c.post_group]);
        let pre = Image { keys: &c.pre, groups: &pre, counters: &c.pre_counters };
        let post = Image { keys: &c.post, groups: &post, counters: &c.post_counters };
        (
            outcome::by_outcome_with_nominations(&c.findings, &pre, &post, 0, &[], pairs),
            outcome::not_waived_with_nominations(&c.findings, &pre, &post, 0, &[], pairs),
        )
    };
    let pairs = std::slice::from_ref(&pair);
    let joint = || {
        let mut c = pending_default();
        c.findings.extend([finding(FindingKind::Removed, 8), finding(FindingKind::Added, 9)]);
        c
    };
    let (tier, left) = sides(&joint(), pairs);
    let tier = tier.unwrap();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!((tier.keys, tier.nominations.as_slice()), (3, pairs));
    let rows: Vec<_> =
        tier.waived.iter().map(|w| (w.cause.as_str(), w.kind.as_str(), w.keys)).collect();
    assert_eq!(
        rows,
        [
            (outcome::DEFAULT_PENDING, "default_argument", 1),
            ("nomination/clear", "using_directive", 2)
        ]
    );
    assert_eq!(tier.templates, [WaivedTemplate { name: "f<int>".into(), keys: 1 }]);

    // The pair is not clear.
    let (tier, left) = sides(&joint(), &[]);
    assert_eq!(tier, Err(Refused::Finding(FindingKind::Removed)));
    assert_eq!(left.iter().map(|w| w.keys).sum::<u64>(), 2, "{left:?}");

    // The default does not match: other positions, then no pending cause.
    let mut c = joint();
    c.post[0].pending_defaults = vec![1];
    let (tier, left) = sides(&c, pairs);
    assert_eq!(tier, Err(Refused::Finding(FindingKind::Indeterminate)));
    assert_eq!(left.iter().map(|w| w.keys).sum::<u64>(), 1, "{left:?}");
    let mut c = joint();
    for k in [&mut c.pre[0], &mut c.post[0]] {
        k.causes = vec![UNACC.into()];
    }
    assert_eq!(sides(&c, pairs).0, Err(Refused::Finding(FindingKind::Indeterminate)));

    // A change beside the two has no rule of its own here.
    let mut c = joint();
    c.findings.push(finding(FindingKind::Changed, 10));
    assert_eq!(sides(&c, pairs).0, Err(Refused::Finding(FindingKind::Changed)));

    // One key claimed by both. The pair does not consume the default's
    // finding, and the default's key cannot serve as a pair's side.
    let claimed = ClearedNomination { removed: d(1), ..pair.clone() };
    let mut c = joint();
    c.findings[1].key = Some(d(1));
    let (tier, _) = sides(&c, std::slice::from_ref(&claimed));
    assert!(tier.is_ok(), "two findings of one key, one per rule: {tier:?}");
    c.findings.remove(0);
    let (tier, _) = sides(&c, std::slice::from_ref(&claimed));
    assert_eq!(tier, Err(Refused::Inconsistent { key: d(1) }));
}

/// WP-794: undecided rows count as equal only if all that both walks recorded
/// of them is equal, and if nothing else speaks against the observer. Each case
/// takes back one of these conditions.
/// The cause of a lookup whose set can lack a candidate.
const LOOKUP_INCOMPLETE: &str = "unaccounted substitution/lookup-incomplete";

/// A row with [`LOOKUP_INCOMPLETE`] is never an equal row, whatever the other
/// image has: the same candidate can be missing in both. The reader is not
/// listed for the comparison of what its compiler emits, but refused by R5
/// (`wp794_a_reader_of_equal_undecided_rows_is_listed_and_not_accepted`).
#[test]
fn wp794_a_lookup_set_that_can_lack_a_candidate_is_no_equal_row() {
    type Causes = &'static [&'static str];
    let only: Causes = &[LOOKUP_INCOMPLETE];
    let beside: Causes = &[UNACC, LOOKUP_INCOMPLETE];
    let plain: Causes = &[UNACC];
    let case = |pre: Causes, post: Causes| {
        let mut c = Case::good();
        c.pre = vec![facts(1, pre, "vector"), facts(2, &[DIVERGED], "map")];
        c.post = vec![facts(1, post, "vector"), facts(2, &[DIVERGED], "map")];
        c
    };
    assert_eq!(case(plain, plain).equal_undecided(&[]), Some(2));
    let marked = [(only, only), (beside, beside), (only, plain), (plain, only), (beside, plain)];
    for (pre, post) in marked {
        let c = case(pre, post);
        assert_eq!(c.equal_undecided(&[]), None, "{pre:?} {post:?}");
        assert_eq!(c.run().unwrap_err().rule(), "r5", "{pre:?} {post:?}");
    }
}

#[test]
fn wp794_undecided_rows_are_equal_only_as_a_whole() {
    use slip_model::verdict::{ClearedNomination, DirectiveSite};
    type Edit = fn(&mut Case);
    let equal = |cause: &str| {
        let mut c = Case::good();
        c.pre = vec![facts(1, &[cause], "vector"), facts(2, &[DIVERGED], "map")];
        c.post = c.pre.clone();
        c
    };
    for cause in [UNACC, DIVERGED, MISS_DISCARDED, MISS_GATE] {
        assert_eq!(equal(cause).equal_undecided(&[]), Some(2), "{cause}");
    }
    let mut both_kinds = equal(UNACC);
    both_kinds.findings[0].kind = FindingKind::Indeterminate;
    assert_eq!(both_kinds.equal_undecided(&[]), Some(2));
    // The name of a template is only for the report.
    let mut named = equal(UNACC);
    named.post[0].template = "other".into();
    assert_eq!(named.equal_undecided(&[]), Some(2));

    let edits: [(&str, Edit); 17] = [
        ("no row", |c| {
            c.findings.clear();
            c.pre.clear();
            c.post.clear();
        }),
        ("another cause", |c| c.post[0].causes = vec![DIVERGED.into()]),
        ("one cause more", |c| c.post[0].causes.push(DIVERGED.into())),
        ("another kind of substitution", |c| c.post[0].subst_kind = "alias".into()),
        ("another kind of unit", |c| c.post[0].kinds = vec![KeyKind::Operands]),
        ("other pending defaults", |c| c.post[0].pending_defaults = vec![1]),
        ("one choice more is not recorded", |c| c.post[0].choices = vec![Some(2)]),
        ("no account", |c| c.post[0].choices = vec![None]),
        ("decided in the source", |c| {
            c.pre.remove(0);
        }),
        ("decided in the image", |c| {
            c.post.remove(0);
        }),
        ("another unit", |c| c.post_group = group(&[(1, 11), (2, 20), (3, 30)])),
        ("a unit of the source only", |c| c.post_group = group(&[(2, 20), (3, 30)])),
        ("a changed row", |c| c.findings.push(finding(FindingKind::DerivedChanged, 3))),
        ("an undecided key without a row", |c| {
            c.findings.pop();
        }),
        ("a row counted twice", |c| c.findings.push(c.findings[0].clone())),
        ("a side effect that nothing places", |c| {
            c.findings[0].kind = FindingKind::SideEffectUnplaced;
        }),
        ("a count that is not 0", |c| c.post_counters = counters(1)),
    ];
    for (what, edit) in edits {
        let mut c = equal(UNACC);
        edit(&mut c);
        assert_eq!(c.equal_undecided(&[]), None, "{what}");
    }
    // Where a table is not whole, a missing row would not show.
    for cause in ["substitution/off", "substitution/local", "substitution/module-keys-left-out"] {
        assert_eq!(equal(&format!("unaccounted {cause}")).equal_undecided(&[]), None, "{cause}");
    }

    // The two sides of a cleared pair stand beside the rows, each once.
    let pair = ClearedNomination {
        removed: d(8),
        added: d(9),
        sites: vec![DirectiveSite { file: b"a.h".to_vec(), line: 1, column: 1 }],
    };
    let pairs = std::slice::from_ref(&pair);
    let mut c = equal(UNACC);
    assert_eq!(c.equal_undecided(pairs), None, "a pair without its rows");
    c.findings.push(finding(FindingKind::Removed, 8));
    assert_eq!(c.equal_undecided(pairs), None, "one side of the pair");
    c.findings.push(finding(FindingKind::Added, 9));
    assert_eq!(c.equal_undecided(pairs), Some(2));
    assert_eq!(c.equal_undecided(&[]), None, "a pair that is not cleared");
    c.findings.push(finding(FindingKind::Added, 9));
    assert_eq!(c.equal_undecided(pairs), None, "a side used twice");
    c.findings.pop();
    assert_eq!(c.equal_undecided(&[pair.clone(), pair]), None, "one pair listed twice");
}

/// A cleared alias is one finding, not two (WP-1081).
#[test]
fn wp1081_a_cleared_alias_stands_beside_the_undecided_rows() {
    use slip_model::verdict::{ClearedNomination, DirectiveSite};
    let nomination = |removed, added| ClearedNomination {
        removed: d(removed),
        added: d(added),
        sites: vec![DirectiveSite { file: b"a.h".to_vec(), line: 1, column: 1 }],
    };
    let (alias, directive) = (nomination(7, 7), nomination(8, 9));
    let one = std::slice::from_ref(&alias);
    let mut c = Case::good();
    c.pre = vec![facts(1, &[UNACC], "vector"), facts(2, &[DIVERGED], "map")];
    c.post = c.pre.clone();
    assert_eq!(c.equal_undecided(one), None, "an alias without its row");
    c.findings.push(finding(FindingKind::Changed, 7));
    assert_eq!(c.equal_undecided(one), Some(2));
    assert_eq!(c.equal_undecided(&[]), None, "an alias that is not cleared");
    assert_eq!(c.equal_undecided(&[nomination(6, 6)]), None, "another alias is cleared");
    assert_eq!(c.equal_undecided(&[alias.clone(), alias.clone()]), None, "one listed twice");
    let both = [alias, directive];
    assert_eq!(c.equal_undecided(&both), None, "a directive without its rows");
    c.findings.push(finding(FindingKind::Removed, 8));
    assert_eq!(c.equal_undecided(&both), None, "one side of the directive");
    c.findings.push(finding(FindingKind::Added, 9));
    assert_eq!(c.equal_undecided(&both), Some(2));
    c.findings.push(finding(FindingKind::Changed, 7));
    assert_eq!(c.equal_undecided(&both), None, "the row of the alias twice");
}

/// Makes the first row one of an own declaration. Its units are (key,
/// digest); those with a digest from 50 on are closed.
fn own(c: &mut Case, pre: &[(u8, u8)], post: &[(u8, u8)]) {
    c.findings[0].kind = FindingKind::Indeterminate;
    for (to, units) in [(&mut c.pre_group, pre), (&mut c.post_group, post)] {
        *to = group(&[units, &[(2, 20), (3, 30)]].concat());
        for unit in to.units.iter_mut().flatten().filter(|u| u.digest >= d(50)) {
            unit.flags = 0;
            to.indeterminate -= 1;
        }
    }
}

/// WP-799: a row that is not equal goes to the comparison and does not refuse
/// the observer by itself, unless it is a declaration of its own. Each case
/// changes one thing; what is expected is the equal rows and the other keys.
#[test]
fn rows_of_what_a_template_could_find_may_differ() {
    type Edit = fn(&mut Case);
    let undecided = |edit: Edit| {
        let mut c = Case::good();
        c.pre = vec![facts(1, &[UNACC], "vector"), facts(2, &[DIVERGED], "map")];
        c.post = c.pre.clone();
        edit(&mut c);
        let (a, b) = ([&c.pre_group], [&c.post_group]);
        let pre = Image { keys: &c.pre, groups: &a, counters: &c.pre_counters };
        let post = Image { keys: &c.post, groups: &b, counters: &c.post_counters };
        let found = outcome::undecided(&c.findings, &pre, &post, &[], &[], &[])?;
        let keys = found.differing.iter().map(|f| f.key.unwrap()).collect::<Vec<_>>();
        Some((found.equal, keys))
    };
    let differ: [(&str, Edit, u64, &[u8]); 7] = [
        ("nothing", |_| {}, 2, &[]),
        ("changed", |c| c.findings.push(finding(FindingKind::DerivedChanged, 3)), 2, &[3]),
        ("another cause", |c| c.post[0].causes = vec![DIVERGED.into()], 1, &[1]),
        ("decided in the source", |c| drop(c.pre.remove(0)), 1, &[1]),
        ("decided in the image", |c| drop(c.post.remove(1)), 1, &[2]),
        ("another unit", |c| c.post_group = group(&[(1, 11), (2, 20), (3, 30)]), 1, &[1]),
        ("a unit of the source only", |c| c.post_group = group(&[(2, 20), (3, 30)]), 1, &[1]),
    ];
    for (what, edit, equal, keys) in differ {
        let keys = keys.iter().map(|&k| d(k)).collect();
        assert_eq!(undecided(edit), Some((equal, keys)), "{what}");
    }
    // A declaration of its own is undecided in the same way, or it refuses.
    let equal: Edit = |c| own(c, &[(1, 10), (1, 50)], &[(1, 10), (1, 50)]);
    assert_eq!(undecided(equal), Some((2, vec![])), "equal in both images");
    let refused: [(&str, Edit); 19] = [
        ("its own, open in the source only", |c| {
            own(c, &[(1, 10)], &[(1, 50)]);
            c.post.remove(0);
        }),
        ("its own, open in the image only", |c| {
            own(c, &[(1, 50)], &[(1, 10)]);
            c.pre.remove(0);
        }),
        ("its own, another closed unit beside the open one", |c| {
            own(c, &[(1, 10), (1, 50)], &[(1, 10), (1, 51)]);
        }),
        ("its own, one more open unit", |c| own(c, &[(1, 10)], &[(1, 10), (1, 11)])),
        ("its own, one more closed unit", |c| own(c, &[(1, 10), (1, 50)], &[(1, 10)])),
        ("its own, for another cause", |c| {
            own(c, &[(1, 10)], &[(1, 10)]);
            c.post[0].causes = vec![DIVERGED.into()];
        }),
        ("a direct difference", |c| c.findings.push(finding(FindingKind::Changed, 3))),
        ("a definition removed", |c| c.findings.push(finding(FindingKind::Removed, 3))),
        ("a definition added", |c| c.findings.push(finding(FindingKind::Added, 3))),
        ("its own, that differs", |c| own(c, &[(1, 10)], &[(1, 11)])),
        ("its own, in one image", |c| own(c, &[(1, 10)], &[])),
        ("a changed row without a key", |c| {
            c.findings.push(Finding { key: None, ..finding(FindingKind::DerivedChanged, 3) });
        }),
        ("a changed row counted twice", |c| {
            c.findings.push(finding(FindingKind::DerivedChanged, 1));
        }),
        ("a table that is not whole", |c| {
            c.findings.push(finding(FindingKind::DerivedChanged, 3));
            c.post_counters = counters(1);
        }),
        ("a table of the source that is not whole", |c| {
            c.findings.push(finding(FindingKind::DerivedChanged, 3));
            c.pre_counters = counters(1);
        }),
        ("a key open in the source that no finding names", |c| {
            c.pre.push(facts(4, &[UNACC], "set"));
        }),
        ("a key open in the image that no finding names", |c| {
            c.post.push(facts(4, &[UNACC], "set"));
        }),
        ("a lookup that can lack a candidate, beside a row that differs", |c| {
            c.findings.push(finding(FindingKind::DerivedChanged, 3));
            c.pre[1].causes = vec![LOOKUP_INCOMPLETE.into()];
            c.post[1].causes = vec![LOOKUP_INCOMPLETE.into()];
        }),
        ("such a lookup in the row that differs", |c| {
            c.post[0].causes = vec![LOOKUP_INCOMPLETE.into()];
        }),
    ];
    for (what, edit) in refused {
        assert_eq!(undecided(edit), None, "{what}");
    }
}

/// The equal rows and the keys of those that differ in [`Case::good`] with two
/// equal undecided rows and `more`, when `sets_only` is what step 2r marked.
fn with_marked(more: &[Finding], sets_only: &[Digest]) -> Option<(u64, Vec<u8>)> {
    with_pairs(more, sets_only, &[])
}

/// The same with the assertions that step 2r paired.
fn with_pairs(
    more: &[Finding],
    sets_only: &[Digest],
    pairs: &[AssertionPair],
) -> Option<(u64, Vec<u8>)> {
    let mut c = Case::good();
    c.pre = vec![facts(1, &[UNACC], "vector"), facts(2, &[DIVERGED], "map")];
    c.post = c.pre.clone();
    c.findings.extend_from_slice(more);
    let (a, b) = ([&c.pre_group], [&c.post_group]);
    let pre = Image { keys: &c.pre, groups: &a, counters: &c.pre_counters };
    let post = Image { keys: &c.post, groups: &b, counters: &c.post_counters };
    let found = outcome::undecided(&c.findings, &pre, &post, &[], sets_only, pairs)?;
    Some((found.equal, found.differing.iter().map(|f| f.key.unwrap().0[0]).collect()))
}

/// WP-875: a `changed` row that step 2r marked is one that differs, beside the
/// others. The tier does not know of it: it accepts no `changed` row.
#[test]
fn sets_only_changed_is_a_row_that_differs() {
    let changed = |k| finding(FindingKind::Changed, k);
    let marked = [3, 4].map(d);
    assert_eq!(with_marked(&[changed(3)], &marked), Some((2, vec![3])));
    let more = [changed(4), finding(FindingKind::DerivedChanged, 5), changed(3)];
    assert_eq!(with_marked(&more, &marked), Some((2, vec![3, 4, 5])));
    let mut c = Case::good();
    c.findings.push(changed(3));
    assert!(c.run().is_err());
}

/// WP-875: every other `changed` row refuses the observer, also beside a marked
/// one, and a mark says nothing for another kind of row or for a second one.
#[test]
fn other_changed_still_refuses() {
    let changed = |k| finding(FindingKind::Changed, k);
    let marked = [d(3)];
    assert_eq!(with_marked(&[changed(4)], &marked), None);
    assert_eq!(with_marked(&[changed(3), changed(4)], &marked), None);
    assert_eq!(with_marked(&[changed(3), changed(3)], &marked), None);
    assert_eq!(with_marked(&[changed(3)], &[]), None);
    for kind in [FindingKind::Removed, FindingKind::Added, FindingKind::SideEffectUnplaced] {
        assert_eq!(with_marked(&[finding(kind, 3)], &marked), None, "{kind:?}");
    }
}

/// The assertion with keys 4 and 5 of the class 3.
const PAIR: AssertionPair =
    AssertionPair { gone: Digest([4; 32]), new: Digest([5; 32]), class: Digest([3; 32]) };

/// WP-877: the two findings of a paired assertion are one row that differs, and
/// its class is another. The tier does not know of it.
#[test]
fn paired_assertion_is_one_row_that_differs() {
    let rows = [
        finding(FindingKind::Added, 5),
        finding(FindingKind::Changed, 3),
        finding(FindingKind::Removed, 4),
    ];
    assert_eq!(with_pairs(&rows, &[d(3)], &[PAIR]), Some((2, vec![3, 4])));
    // Without the mark of the class, or without the pair, it refuses.
    assert_eq!(with_pairs(&rows, &[], &[PAIR]), None);
    assert_eq!(with_pairs(&rows, &[d(3)], &[]), None);
    // A second pair that has a side of the first.
    for other in [AssertionPair { new: d(6), ..PAIR }, AssertionPair { gone: d(6), ..PAIR }] {
        assert_eq!(with_pairs(&rows, &[d(3)], &[PAIR, other]), None);
    }
    let mut c = Case::good();
    c.findings.extend(rows);
    assert!(c.run().is_err());
}

/// WP-877: a `removed` row that no pair has refuses, beside a pair too, and so
/// does a pair whose `added` row is missing.
#[test]
fn lone_removed_still_refuses() {
    let class = finding(FindingKind::Changed, 3);
    let removed = |k| finding(FindingKind::Removed, k);
    let added = |k| finding(FindingKind::Added, k);
    assert_eq!(with_pairs(&[class.clone(), removed(4)], &[d(3)], &[]), None);
    assert_eq!(with_pairs(&[class.clone(), removed(4)], &[d(3)], &[PAIR]), None);
    let beside = [class.clone(), removed(4), added(5), removed(6)];
    assert_eq!(with_pairs(&beside, &[d(3)], &[PAIR]), None);
    // The keys the other way round are not the pair.
    assert_eq!(with_pairs(&[class, removed(5), added(4)], &[d(3)], &[PAIR]), None);
}

/// WP-877: the same of an `added` row.
#[test]
fn lone_added_still_refuses() {
    let class = finding(FindingKind::Changed, 3);
    let added = |k| finding(FindingKind::Added, k);
    assert_eq!(with_pairs(&[class.clone(), added(5)], &[d(3)], &[]), None);
    assert_eq!(with_pairs(&[class.clone(), added(5)], &[d(3)], &[PAIR]), None);
    let beside = [class, finding(FindingKind::Removed, 4), added(5), added(6)];
    assert_eq!(with_pairs(&beside, &[d(3)], &[PAIR]), None);
}
