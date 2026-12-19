//! Review probe (WP-279 round 1): R2's `not_waived` cause is the refused
//! image's first cause (spec/verify.md §4 step 5 "What was not waived").
#![allow(dead_code, unused_imports)]
use slip_model::digests::{Group, GroupClass, Unit};
use slip_model::keys::KeyKind;
use slip_model::verdict::{Finding, FindingKind, NotWaived, Waived, WaivedTemplate};
use slip_model::{Counter, Digest};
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
        by_outcome(&self.findings, &pre, &post, self.relaxed)
    }

    /// What each rule did not waive (§4 step 5 "What was not waived").
    fn not_waived(&self) -> Vec<NotWaived> {
        let pre_groups = [&self.pre_group];
        let post_groups = [&self.post_group];
        let pre = Image { keys: &self.pre, groups: &pre_groups, counters: &self.pre_counters };
        let post = Image { keys: &self.post, groups: &post_groups, counters: &self.post_counters };
        not_waived(&self.findings, &pre, &post, self.relaxed)
    }
}

/// One census entry.
fn nw(rule: &str, cause: &str, kind: &str, keys: u64) -> NotWaived {
    NotWaived { rule: rule.to_owned(), cause: cause.to_owned(), kind: kind.to_owned(), keys }
}


/// R2 refuses the PRE image only (its key has a class unit); the post
/// image's first cause is another. The census names the refused image's
/// first cause, as the spec says, not the shown (post) image's.
#[test]
fn zz279_r2_names_the_refused_images_first_cause() {
    let mut c = Case::good();
    c.pre[0].kinds = vec![KeyKind::Class];
    c.pre[0].causes = vec![DIVERGED.to_owned()];
    c.post[0].causes = vec![UNACC.to_owned()];
    assert_eq!(c.run().unwrap_err().rule(), "r2");
    assert_eq!(c.not_waived(), vec![nw("r2", DIVERGED, KeyKind::Class.name(), 1)]);
}
