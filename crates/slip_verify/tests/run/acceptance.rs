//! §7.4 (WP-284): one acceptance result for every consumer. Per observer a
//! tier (`strict`, `by_outcome`, `not_accepted`) with its reasons from the
//! closed list, and one run tier with the run-wide reasons. Golden reports
//! for each shape, and the rules each named test holds against a mutant.

use slip_model::Counter;
use slip_model::agreement::{How, Named, RuleUse, Use};
use slip_model::digests::GroupClass;
use slip_model::relaxed::{Accepted, CHANGED_OWNED, CHANGED_PREMISE, CHANGED_STRING, ChangedSite};
use slip_model::result::RunReason;
use slip_verify::ownership::OwnershipFoldResult;
use slip_verify::run::acceptance::{Acceptance, NotCompared, Reason, Tier};
use slip_verify::run::migration::{MigrationReason, MigrationTier};

use super::migration::{add_parse, input, overlay_only, rule_shard, with_overlay};
use super::{
    Declared, FindingKind, MAP_OK, Report, Shard, State, Status, d, existing_declared,
    existing_report, finding, golden, header, mismatch, tier_shard, unparsed_shard, verified,
};

/// A report without rules over `plan` observers with `shards` added in
/// order: the form `rename` and `check` give (no closed world).
fn plain(plan: u64, shards: &[Shard]) -> Report {
    let mut r = Report::new(header(vec![], plan), &Declared::none());
    for s in shards {
        r.add(&s.observer, b"/s/main.cpp", Some(s), MAP_OK);
    }
    r
}

fn tiers(a: &Acceptance) -> Vec<Tier> {
    a.observers.iter().map(|o| o.tier).collect()
}

/// A `mismatch` the tier refused by `rule` (counter
/// `verify.outcome.refused.<rule>`, §7.2).
fn refused(obs: u8, rule: &str) -> Shard {
    let mut s = tier_shard(obs, 2, false);
    s.counters.push(Counter { name: format!("verify.outcome.refused.{rule}"), value: 1 });
    s.counters.sort_by(|a, b| a.name.cmp(&b.name));
    s
}

/// A shard of a run under `declared`'s rules in the tier of §4 step 5.
fn rule_tier_shard(obs: u8, declared: &Declared) -> Shard {
    let mut s = tier_shard(obs, 1, true);
    s.verdict.as_mut().unwrap().rules = declared.rules_id();
    s.rule_use = Some(RuleUse {
        created: Vec::new(),
        rules: declared.rules_id(),
        uses: vec![],
        kept: vec![],
        named: Vec::new(),
        named_more: [0; 3],
    });
    s.ownership = Some(Vec::new());
    s.validate().expect("valid shard");
    s
}

/// `s` with one accepted pattern difference: a changed set site with
/// `rows` witnesses and `flags`.
fn with_pattern(mut s: Shard, rows: u64, flags: u64) -> Shard {
    s.rule_use.as_mut().unwrap().uses = vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }];
    s.relaxed = Some(vec![Accepted {
        class: GroupClass::Declared,
        key: d(6),
        relaxed: d(7),
        pattern: d(8),
        changed: vec![ChangedSite { index: 0, rows, flags }],
        strings: 0,
        file: b"/s/shared.h".to_vec(),
        name: "pattern".into(),
        uninstantiated: Vec::new(),
    }]);
    s
}

/// A run under one namespace rule over two observers: the first with
/// `first`'s pattern site, the second in the tier of §4 step 5. The
/// closed world is requested (the migration's form) when `closed_world`,
/// with the migration's verdicts when `migration`.
fn pattern_run(closed_world: bool, migration: bool, rows: u64, flags: u64) -> Report {
    let declared = existing_declared(&[], &[]);
    let report = existing_report(&declared, 2);
    let mut report = if migration {
        with_overlay(report, closed_world, false, vec![])
    } else {
        overlay_only(report, closed_world, false, vec![])
    };
    add_parse(&mut report, 0, with_pattern(rule_shard(1, &declared), rows, flags));
    add_parse(&mut report, 1, rule_tier_shard(2, &declared));
    report.set_ownership(OwnershipFoldResult { folded_observers: 2, ..Default::default() });
    report
}

fn render(name: &str, a: &Acceptance) -> String {
    format!(
        "## {name}\n{}\n{}\n",
        a.tier_line(),
        slip_model::json::write_pretty(&a.to_json()).unwrap()
    )
}

/// §7.4: the golden reports of `acceptance()`, one per shape: all strict;
/// strict beside by outcome; every observer by outcome (C4); a `mismatch`
/// outside the tier; one the tier refused; a partial run; an observer not
/// parsed; a waived and an unwaived pattern site of a closed-world run
/// (C1); an owned site without the closed world (C3).
#[test]
fn s7_4_acceptance_golden() {
    let mut out = String::new();
    let shapes: Vec<(&str, Report)> = vec![
        ("strict", plain(2, &[verified(1), verified(2)])),
        ("strict_and_by_outcome", plain(2, &[verified(1), tier_shard(2, 3, true)])),
        ("all_by_outcome", plain(2, &[tier_shard(1, 1, true), tier_shard(2, 2, true)])),
        (
            "mismatch_outside_the_tier",
            plain(
                2,
                &[verified(1), mismatch(2, vec![finding(FindingKind::Changed, 3, "/a.h", "f")])],
            ),
        ),
        ("refused_by_the_tier", plain(2, &[tier_shard(1, 1, true), refused(2, "r4")])),
        ("partial", plain(3, &[verified(1), tier_shard(2, 1, true)])),
        (
            "not_parsed",
            plain(2, &[tier_shard(1, 1, true), unparsed_shard(2, Status::Diagnosed, "e")]),
        ),
    ];
    for (name, r) in &shapes {
        out.push_str(&render(name, &r.acceptance()));
    }
    for (name, rows, flags, closed_world) in [
        ("pattern_waived", 0, CHANGED_OWNED, true),
        ("pattern_unwaived", 0, 0, true),
        ("pattern_owned_without_closed_world", 1, CHANGED_OWNED, false),
        ("pattern_unwitnessed_without_closed_world", 0, 0, false),
    ] {
        out.push_str(&render(name, &pattern_run(closed_world, false, rows, flags).acceptance()));
    }
    golden("acceptance.txt", &out);
}

/// §7.4 C4: a run whose every observer is by outcome (none strict, none
/// unchanged) is accepted by outcome; the run is strict only when the
/// strict verdict is `verified`.
#[test]
fn s7_4_every_observer_by_outcome_is_accepted() {
    let a = plain(2, &[tier_shard(1, 1, true), tier_shard(2, 2, true)]).acceptance();
    assert_eq!(tiers(&a), [Tier::ByOutcome; 2]);
    assert_eq!((a.run, a.reasons.as_slice()), (Tier::ByOutcome, &[][..]));
    assert_eq!(a.mismatch_by_outcome(), 2);
    let a = plain(2, &[verified(1), verified(2)]).acceptance();
    assert_eq!((a.run, a.counts()), (Tier::Strict, [2, 0, 0, 0]));
    let a = plain(2, &[verified(1), tier_shard(2, 1, true)]).acceptance();
    assert_eq!((a.run, a.counts()), (Tier::ByOutcome, [1, 1, 0, 0]));
}

/// §7.4: a `mismatch` outside the tier is not accepted, with its findings
/// by kind, and so is one the tier refused, with the rule; either bars the
/// run.
#[test]
fn s7_4_a_mismatch_outside_the_tier_is_not_accepted() {
    let outside = mismatch(2, vec![finding(FindingKind::Changed, 3, "/a.h", "f")]);
    let a = plain(2, &[verified(1), outside]).acceptance();
    assert_eq!(tiers(&a), [Tier::Strict, Tier::NotAccepted]);
    assert_eq!(a.observers[1].reasons, [Reason::Finding { kind: FindingKind::Changed, n: 1 }]);
    assert_eq!(a.run, Tier::NotAccepted);
    // Every finding derived_indeterminate, no section 49: still outside.
    let a = plain(2, &[verified(1), tier_shard(2, 2, false)]).acceptance();
    assert_eq!(a.run, Tier::NotAccepted);
    assert_eq!(
        a.observers[1].reasons,
        [Reason::Finding { kind: FindingKind::DerivedIndeterminate, n: 2 }]
    );
    let a = plain(2, &[verified(1), refused(2, "r3")]).acceptance();
    assert_eq!(a.run, Tier::NotAccepted);
    assert!(a.observers[1].reasons.contains(&Reason::TierRule { rule: "r3".into() }));
}

/// §7.4: a shard whose section 49 waives a `derived_changed` finding is
/// not believed (§7.2: every waived finding is `derived_indeterminate`):
/// `failed`, not by outcome.
#[test]
fn s7_4_a_derived_changed_finding_is_never_by_outcome() {
    let mut s = tier_shard(2, 2, true);
    let v = s.verdict.as_mut().unwrap();
    v.findings[0].kind = FindingKind::DerivedChanged;
    s.counters = super::counters_all([0, 0, 0, 0, 1, 1, 0, 0, 0])
        .into_iter()
        .chain([Counter { name: "verify.outcome.waived".into(), value: 2 }])
        .collect();
    s.counters.sort_by(|a, b| a.name.cmp(&b.name));
    let a = plain(2, &[verified(1), s]).acceptance();
    assert_eq!(a.observers[1].state, State::Failed);
    assert_eq!(a.observers[1].tier, Tier::NotAccepted);
    assert_eq!(a.run, Tier::NotAccepted);
}

/// §7.4: a partial run is never by outcome (`partial`), whatever its
/// observers.
#[test]
fn s7_4_a_partial_run_is_not_by_outcome() {
    let a = plain(3, &[verified(1), tier_shard(2, 1, true)]).acceptance();
    assert_eq!(tiers(&a), [Tier::Strict, Tier::ByOutcome]);
    assert_eq!((a.run, a.reasons.as_slice()), (Tier::NotAccepted, &[RunReason::Partial][..]));
}

/// §7.4 C1: strict is not "verified or unchanged". A verified observer
/// with an unwitnessed pattern site is by outcome when the closed world
/// waives it, else not accepted (`pattern_residue`), as the migration's
/// verdicts say; a run that does not attribute its sites is barred by any.
#[test]
fn s7_4_c1_an_unwitnessed_pattern_site_is_never_strict() {
    let waived = pattern_run(true, false, 0, CHANGED_OWNED).acceptance();
    assert_eq!(tiers(&waived), [Tier::ByOutcome, Tier::ByOutcome]);
    assert_eq!(waived.observers[0].state, State::Verified);
    assert_eq!(waived.run, Tier::ByOutcome);
    let unwaived = pattern_run(true, false, 0, 0).acceptance();
    assert_eq!(tiers(&unwaived), [Tier::NotAccepted, Tier::ByOutcome]);
    assert_eq!(unwaived.observers[0].reasons, [Reason::PatternResidue { sites: 1 }]);
    assert_eq!(unwaived.reasons, [RunReason::PatternResidue]);
    assert_eq!(unwaived.run, Tier::NotAccepted);
    // Without the closed world the comparison does not attribute the site.
    let open = pattern_run(false, false, 0, 0).acceptance();
    assert_eq!(open.reasons, [RunReason::PatternResidue]);
    assert_eq!(open.run, Tier::NotAccepted);
}

/// WP-526: a deferred string site without an instantiation is the same
/// residue as a set site: by outcome under the closed world, not accepted
/// without it, and strict never. It needs no used namespace rule. With an
/// instantiation it bars nothing.
#[test]
fn wp526_an_unwitnessed_string_site_is_residue() {
    let run = |closed_world, rows, flags| {
        let declared = existing_declared(&[], &[]);
        let mut report = overlay_only(existing_report(&declared, 1), closed_world, false, vec![]);
        let mut s = with_pattern(rule_shard(1, &declared), rows, CHANGED_STRING | flags);
        s.rule_use.as_mut().unwrap().uses.clear();
        s.relaxed.as_mut().unwrap()[0].strings = 1;
        let counts = [("deferred_strings", 1), ("unwitnessed_strings", u64::from(rows == 0))];
        for (name, value) in counts.into_iter().filter(|c| c.1 > 0) {
            s.counters.push(Counter { name: format!("verify.relaxed.{name}"), value });
        }
        s.counters.sort_by(|a, b| a.name.cmp(&b.name));
        add_parse(&mut report, 0, s);
        report.set_ownership(OwnershipFoldResult { folded_observers: 1, ..Default::default() });
        report
    };
    let waived = run(true, 0, CHANGED_OWNED);
    assert_eq!(waived.acceptance().run, Tier::ByOutcome);
    assert_eq!(waived.unwitnessed_patterns().len(), 1);
    let unowned = run(true, 0, 0);
    assert_eq!(unowned.acceptance().run, Tier::NotAccepted);
    let open = run(false, 0, 0);
    assert_eq!(open.acceptance().reasons, [RunReason::PatternResidue]);
    assert!(open.has_unwitnessed_patterns());
    let seen = run(true, 1, CHANGED_OWNED);
    assert_eq!(seen.acceptance().run, Tier::Strict);
    assert!(!seen.has_unwitnessed_patterns());
}

/// §7.4 C3: the closed world is needed only beside a changed site, here a set
/// site, with `CHANGED_OWNED` (or when requested); a run that did not request it and
/// has one is not by outcome. A witnessed site without the bit needs none.
#[test]
fn s7_4_c3_an_owned_set_site_needs_the_closed_world() {
    let owned = pattern_run(false, false, 1, CHANGED_OWNED).acceptance();
    assert_eq!(tiers(&owned), [Tier::Strict, Tier::ByOutcome]);
    assert_eq!(owned.reasons, [RunReason::PatternPremiseIncomplete]);
    assert_eq!(owned.run, Tier::NotAccepted);
    let plain_site = pattern_run(false, false, 1, 0).acceptance();
    assert_eq!((plain_site.run, plain_site.reasons.as_slice()), (Tier::ByOutcome, &[][..]));
}

/// §7.4: a run that requested the closed world and did not complete it (an
/// observer not selected) is not accepted. An observer without a site that
/// needs the premise keeps the tier that the open world gives it.
#[test]
fn s7_4_a_requested_incomplete_premise_is_the_open_world() {
    let declared = existing_declared(&[], &[]);
    let mut r = overlay_only(existing_report(&declared, 3), true, false, vec![]);
    add_parse(&mut r, 0, rule_shard(1, &declared));
    add_parse(&mut r, 1, rule_tier_shard(2, &declared));
    r.set_ownership(OwnershipFoldResult { folded_observers: 2, ..Default::default() });
    let a = r.acceptance();
    assert_eq!(tiers(&a), [Tier::Strict, Tier::ByOutcome]);
    assert_eq!(a.reasons, [RunReason::Partial, RunReason::PatternPremiseIncomplete]);
    assert_eq!(a.run, Tier::NotAccepted);
}

/// A run of three observers in the closed world, whose first has a site with
/// `flags`: the second is in the tier of §4 step 5, the third is `last`.
fn premise_run(migration: bool, first: Shard, flags: u64, last: Shard) -> Report {
    let declared = existing_declared(&[], &[]);
    let report = existing_report(&declared, 3);
    let mut r = if migration {
        with_overlay(report, true, false, vec![])
    } else {
        overlay_only(report, true, false, vec![])
    };
    add_parse(&mut r, 0, with_pattern(first, 1, flags));
    add_parse(&mut r, 1, rule_tier_shard(2, &declared));
    let folded_observers = 2 + u64::from(last.verdict.is_some());
    add_parse(&mut r, 2, last);
    r.set_ownership(OwnershipFoldResult { folded_observers, ..Default::default() });
    r
}

/// Bit 2 says that the comparison had the closed world, for a read-only
/// template too: no line about a site with it calls the template owned.
#[test]
fn wp730_the_report_does_not_call_a_template_owned() {
    let text = pattern_run(true, false, 0, CHANGED_OWNED | CHANGED_PREMISE).to_text();
    let lines: Vec<_> = text.lines().filter(|l| l.contains("pattern")).collect();
    assert!(lines.iter().any(|l| l.starts_with("  unwitnessed pattern: ")), "{text}");
    assert!(lines.contains(&"  waived pattern_unwitnessed 1"), "{text}");
    assert!(lines.iter().all(|l| !l.contains("owned")), "{text}");
}

/// §7.4 `provisional` (WP-730): an observer with a site that only the closed
/// world lets pass, while another observer was not compared, is neither
/// accepted nor refused, whatever its state. Its reason names the other one.
/// Once every observer is compared it is accepted, and one that differs in
/// anything else is refused as in the open world.
#[test]
fn wp730_an_observer_on_an_incomplete_premise_is_provisional() {
    let declared = existing_declared(&[], &[]);
    let rests = CHANGED_OWNED | CHANGED_PREMISE;
    let broken = || {
        let mut s = unparsed_shard(3, Status::Diagnosed, "e");
        s.verdict = None;
        s
    };
    let cause = Reason::ClosedWorldIncomplete {
        n: 1,
        first: Some(NotCompared {
            observer: d(3),
            main: b"/s/main.cpp".to_vec(),
            state: State::NotParsed,
        }),
    };
    for (first, accepted) in
        [(rule_shard(1, &declared), Tier::Strict), (rule_tier_shard(1, &declared), Tier::ByOutcome)]
    {
        let lost = premise_run(false, first.clone(), rests, broken());
        assert_eq!(lost.verified_by_outcome(), [d(2)], "the provisional one is not counted");
        let lost = lost.acceptance();
        assert_eq!(tiers(&lost), [Tier::Provisional, Tier::ByOutcome, Tier::NotAccepted]);
        assert_eq!(lost.observers[0].reasons, std::slice::from_ref(&cause));
        assert_eq!((lost.run, lost.counts()), (Tier::NotAccepted, [0, 1, 1, 1]));
        assert!(lost.reasons.contains(&RunReason::PatternPremiseIncomplete));
        assert!(
            lost.tier_line().contains("not_accepted 1, provisional 1; run"),
            "{}",
            lost.tier_line()
        );
        // The same site when the open world lets it pass: no premise.
        let open = premise_run(false, first.clone(), CHANGED_OWNED, broken()).acceptance();
        assert_eq!(tiers(&open), [accepted, Tier::ByOutcome, Tier::NotAccepted]);
        let whole = premise_run(false, first, rests, rule_shard(3, &declared)).acceptance();
        assert_eq!(tiers(&whole), [accepted, Tier::ByOutcome, Tier::Strict]);
        assert_eq!(whole.run, Tier::ByOutcome);
    }
    // A finding of its own.
    let mut other = rule_tier_shard(1, &declared);
    other.by_outcome = None;
    other.counters.retain(|c| c.name != "verify.outcome.waived");
    let a = premise_run(false, other, rests, broken()).acceptance();
    assert_eq!(tiers(&a), [Tier::NotAccepted, Tier::ByOutcome, Tier::NotAccepted]);
}

/// The migration's verdicts of such a run: the provisional observer is
/// unverified for want of the premise alone and is no definite rejection. The
/// others have the verdicts of the open world.
#[test]
fn wp730_the_migration_reads_a_provisional_observer() {
    let declared = existing_declared(&[], &[]);
    let broken = || unparsed_shard(3, Status::Diagnosed, "e");
    let first = rule_shard(1, &declared);
    for (flags, tier) in [
        (CHANGED_OWNED | CHANGED_PREMISE, MigrationTier::Unverified),
        (CHANGED_OWNED, MigrationTier::Verified),
    ] {
        let r = premise_run(true, first.clone(), flags, broken());
        let mut given = input(&[]);
        given.plan = header(vec![], 3).plan;
        let judged = r.migration_verdicts(given).unwrap();
        let tiers: Vec<_> = judged.observers.iter().map(|o| o.tier).collect();
        assert_eq!(tiers, [tier, MigrationTier::VerifiedByOutcome, MigrationTier::Unverified]);
        let missing = MigrationReason::OpenWorldEvidenceMissing;
        let want = (tier == MigrationTier::Unverified).then_some(missing);
        assert!(judged.observers[0].reasons.iter().copied().eq(want));
        assert!(judged.observers.iter().skip(1).all(|o| !o.reasons.contains(&missing)));
        assert_eq!(judged.run_wide_failure, tier == MigrationTier::Unverified);
        assert!(r.migration_definite_rejections().rejected.iter().eq([&d(3)]));
    }
}

/// §7.4: the tier is the comparison's, never the consumer's. The same run
/// with and without the migration's verdicts has one acceptance, and the
/// migration's by-outcome rows are its by-outcome observers.
#[test]
fn s7_4_the_tier_does_not_depend_on_the_consumer() {
    for (closed_world, rows, flags) in
        [(true, 0, CHANGED_OWNED), (true, 0, 0), (true, 1, 0), (false, 1, CHANGED_OWNED)]
    {
        let migration = pattern_run(closed_world, true, rows, flags);
        let other = pattern_run(closed_world, false, rows, flags);
        let a = migration.acceptance();
        assert_eq!(a, other.acceptance(), "{closed_world} {rows} {flags}");
        let judged = migration.migration_verdicts(input(&[])).unwrap();
        for (row, o) in judged.observers.iter().zip(&a.observers) {
            assert_eq!(row.observer, o.observer);
            assert_eq!(
                row.tier == MigrationTier::VerifiedByOutcome,
                o.tier == Tier::ByOutcome,
                "{closed_world} {rows} {flags}"
            );
        }
    }
    // A requested premise left incomplete: the same without the migration.
    let declared = existing_declared(&[], &[]);
    let mut r = overlay_only(existing_report(&declared, 3), true, false, vec![]);
    add_parse(&mut r, 0, rule_shard(1, &declared));
    assert!(r.acceptance().reasons.contains(&RunReason::PatternPremiseIncomplete));
}

/// §7.4 C2: the run-wide blockers. Each bars the run, beside an observer
/// by outcome and one strict: a stale observer, pending ownership, an
/// ownership conflict, a kept key no observer held.
#[test]
fn s7_4_c2_run_wide_blockers() {
    let declared = existing_declared(&[], &[]);
    let base = |declared: &Declared, first: Shard, conflicts: u64| {
        let mut r = with_overlay(existing_report(declared, 2), false, false, vec![]);
        add_parse(&mut r, 0, first);
        add_parse(&mut r, 1, rule_tier_shard(2, declared));
        r.set_ownership(OwnershipFoldResult {
            folded_observers: 2,
            total_conflicts: conflicts,
            ..Default::default()
        });
        r.acceptance()
    };
    let clean = base(&declared, rule_shard(1, &declared), 0);
    assert_eq!((clean.run, clean.reasons.as_slice()), (Tier::ByOutcome, &[][..]));

    let mut stale = rule_shard(1, &declared);
    let uses = stale.rule_use.as_mut().unwrap();
    uses.uses = vec![Use { rule: 0, via: 0, direct: 1, kept_via: 0 }];
    uses.named = vec![Named {
        how: How::Direct,
        rule: 0,
        key: d(5),
        keyed: true,
        name: "legacy::stale".into(),
    }];
    let a = base(&declared, stale, 0);
    assert_eq!((a.run, a.reasons.as_slice()), (Tier::NotAccepted, &[RunReason::Stale][..]));
    assert_eq!(a.observers[0].reasons, [Reason::Stale { rule: 0 }]);

    let mut pending = rule_shard(1, &declared);
    pending.ownership_pending = Some(slip_model::ownership::Pending {
        causes: vec!["unsupported ownership/skipped-group-reads-owned-macro".into()],
        file: b"/s/shared.h".to_vec(),
        line: 1,
        column: 1,
    });
    let a = base(&declared, pending, 0);
    assert_eq!(
        (a.run, a.reasons.as_slice()),
        (Tier::NotAccepted, &[RunReason::OwnershipPending][..])
    );
    assert_eq!(a.observers[0].reasons, [Reason::OwnershipPending]);

    let a = base(&declared, rule_shard(1, &declared), 1);
    assert_eq!(
        (a.run, a.reasons.as_slice()),
        (Tier::NotAccepted, &[RunReason::OwnershipConflict][..])
    );

    let kept = existing_declared(&[], &[]).with_kept(vec![d(9)]).unwrap();
    let a = base(&kept, rule_shard(1, &kept), 0);
    assert_eq!(a.run, Tier::NotAccepted);
    assert!(a.reasons.contains(&RunReason::KeptRejected), "{:?}", a.reasons);
}

/// The declaration of a rename rule only (a function `f` renamed `g`),
/// with the files of [`existing_declared`].
pub(super) fn rename_declared() -> Declared {
    use slip_model::keys::{KeyKind, Name, Parent, Rule};
    let rename = Rule {
        parent: Parent::Root,
        kind: KeyKind::Function,
        name: Name::Identifier(b"f".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"g".to_vec()),
    };
    let files = slip_model::transform::Ownership {
        owned: vec![b"/s".to_vec()],
        readonly: vec![],
        rebuilt: vec![],
    };
    Declared::new(vec![rename], vec![], vec![], vec![]).unwrap().with_files(Some(files))
}

/// §9.3, §7.4 (WP-290): whether section 44 bars the run is the
/// declaration's, whatever form the consumer builds the report in: the
/// form of `rename` and `check` (no closed world, no migration verdicts)
/// and the migration's (closed world requested, its verdicts on). Under a
/// namespace rule it is the reason `ownership_pending` in both; under a
/// rename rule only it is the limit `open_configuration` in both, and the
/// run is accepted.
#[test]
fn s9_3_wp290_decision_ignores_the_consumer() {
    for (declared, blocks) in [(existing_declared(&[], &[]), true), (rename_declared(), false)] {
        for migration in [false, true] {
            let report = existing_report(&declared, 2);
            let mut r = if migration {
                with_overlay(report, true, false, vec![])
            } else {
                overlay_only(report, false, false, vec![])
            };
            let mut pending = rule_shard(1, &declared);
            pending.ownership_pending = Some(slip_model::ownership::Pending {
                causes: vec!["unsupported ownership/skipped-group-reads-owned-macro".into()],
                file: b"/s/dep.h".to_vec(),
                line: 2,
                column: 1,
            });
            add_parse(&mut r, 0, pending);
            add_parse(&mut r, 1, rule_tier_shard(2, &declared));
            r.set_ownership(OwnershipFoldResult { folded_observers: 2, ..Default::default() });
            let a = r.acceptance();
            let what = format!("blocks {blocks} migration {migration}");
            assert_eq!(a.reasons.contains(&RunReason::OwnershipPending), blocks, "{what}");
            assert_eq!(a.observers[0].reasons.contains(&Reason::OwnershipPending), blocks);
            assert_eq!(a.limits.len(), usize::from(!blocks), "{what}");
            assert_eq!(a.run == Tier::NotAccepted, blocks, "{what}: {:?}", a.reasons);
            assert_eq!(r.to_text().contains("limit open_configuration at /s/dep.h:2:1"), !blocks);
            if migration {
                let rows = r.migration_verdicts(input(&[])).unwrap().observers;
                let vetoed = rows[0].reasons.contains(&MigrationReason::Ownership);
                assert_eq!(vetoed, blocks, "{what}");
                assert_eq!(rows[0].tier == MigrationTier::Unverified, blocks, "{what}");
            }
        }
    }
}

/// §7.4: no observer accepted is `no_observer`, and the run is not
/// accepted.
#[test]
fn s7_4_no_accepted_observer() {
    let a =
        plain(1, &[mismatch(1, vec![finding(FindingKind::Changed, 3, "/a.h", "f")])]).acceptance();
    assert_eq!((a.run, a.reasons.as_slice()), (Tier::NotAccepted, &[RunReason::NoObserver][..]));
    let a = plain(0, &[]).acceptance();
    assert_eq!((a.run, a.reasons.as_slice()), (Tier::NotAccepted, &[RunReason::NoObserver][..]));
}

/// A `mismatch` with `derived_changed` findings on keys `derived` and
/// `other` (any kind), `n` of the first counted as consequences
/// (`verify.findings.consequence`, §7.2), and `only` written
/// (`verify.outcome.consequence_only`).
fn with_consequences(
    obs: u8,
    derived: &[u8],
    other: &[(FindingKind, u8)],
    n: u64,
    only: bool,
) -> Shard {
    // Findings ascend by (rank, file, key): the other kinds first.
    let mut findings: Vec<_> =
        other.iter().map(|&(kind, k)| finding(kind, k, "/b.h", "other")).collect();
    findings.extend(derived.iter().map(|&k| {
        finding(FindingKind::DerivedChanged, k, "/a.h", "lib::each<int>(int)::<definition>")
    }));
    let mut s = mismatch(obs, findings);
    s.counters.push(Counter { name: "verify.outcome.refused.r1".into(), value: 1 });
    if n > 0 {
        s.counters.push(Counter { name: "verify.findings.consequence".into(), value: n });
    }
    if only {
        s.counters.push(Counter { name: "verify.outcome.consequence_only".into(), value: 1 });
    }
    s.counters.sort_by(|a, b| a.name.cmp(&b.name));
    s
}

/// §7.4 `consequence` (WP-288): the expected consequences of declared
/// changes are listed as `consequence`, not `finding`, and the observer
/// is still `not_accepted`: a label never accepts. Only with the counter:
/// a `derived_changed` without it keeps `finding`.
#[test]
fn s7_4_a_consequence_is_a_label_and_never_accepts() {
    let a = plain(2, &[verified(1), with_consequences(2, &[5], &[], 1, true)]).acceptance();
    assert_eq!(tiers(&a), [Tier::Strict, Tier::NotAccepted]);
    assert_eq!(
        a.observers[1].reasons,
        [Reason::Consequence { n: 1, only: true }, Reason::TierRule { rule: "r1".into() }]
    );
    assert_eq!(a.run, Tier::NotAccepted);
    assert_eq!(a.mismatch_by_outcome(), 0);
    assert_eq!(
        a.consequence_line().as_deref(),
        Some(
            "not accepted: 1 observer(s)\n  1 with differences only in entities \
             holding a declared change (build and tests judge)\n  0 with other differences"
        )
    );
    let json = slip_model::json::write_compact(&a.to_json()).unwrap();
    assert!(json.contains(r#"{"reason":"consequence","n":1,"only":true}"#), "{json}");
    // The same shard without the counter: a finding, and no line.
    let a = plain(2, &[verified(1), with_consequences(2, &[5], &[], 0, false)]).acceptance();
    assert_eq!(
        a.observers[1].reasons[0],
        Reason::Finding { kind: FindingKind::DerivedChanged, n: 1 }
    );
    assert_eq!(a.consequence_line(), None);
}

/// §7.4 `consequence`: an unrelated `derived_changed` in the same
/// observer stays a `finding` (the count is the shard's, of its derived
/// keys reached from a declared change), and a determinate finding of
/// another kind makes it not `only`, whatever the shard says.
#[test]
fn s7_4_a_consequence_beside_other_differences() {
    let a = plain(1, &[with_consequences(1, &[5, 6], &[], 1, false)]).acceptance();
    assert_eq!(
        a.observers[0].reasons[..2],
        [
            Reason::Finding { kind: FindingKind::DerivedChanged, n: 1 },
            Reason::Consequence { n: 1, only: false }
        ]
    );
    let other = [(FindingKind::Changed, 7)];
    let a = plain(1, &[with_consequences(1, &[5], &other, 1, true)]).acceptance();
    assert_eq!(
        a.observers[0].reasons[..2],
        [
            Reason::Finding { kind: FindingKind::Changed, n: 1 },
            Reason::Consequence { n: 1, only: false }
        ]
    );
    assert_eq!(
        a.consequence_line().as_deref(),
        Some(
            "not accepted: 1 observer(s)\n  0 with differences only in entities \
             holding a declared change (build and tests judge)\n  1 with other differences"
        )
    );
    // A count above the observer's derived_changed findings is capped.
    let a = plain(1, &[with_consequences(1, &[5], &[], 4, true)]).acceptance();
    assert_eq!(a.observers[0].reasons[0], Reason::Consequence { n: 1, only: true });
}

/// §7.4 `consequence`'s `only` is settled once every reason of the
/// observer is known (review of WP-288, round 1): a `mismatch` under a
/// namespace rule whose one `derived_changed` the verify job counted as a
/// consequence with `consequence_only`, and whose ownership is pending
/// (§9.3), a reason other than `tier_rule`. `only` is false, and the line
/// counts the observer among the other differences.
#[test]
fn s7_4_only_is_false_beside_another_reason() {
    let declared = existing_declared(&[], &[]);
    let rules = declared.rules_id();
    let mut s = mismatch(
        1,
        vec![finding(FindingKind::DerivedChanged, 5, "/a.h", "lib::each<int>(int)::<definition>")],
    );
    s.verdict.as_mut().unwrap().rules = rules;
    s.rule_use = Some(RuleUse {
        created: Vec::new(),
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
    assert!(reasons.contains(&Reason::OwnershipPending), "{reasons:?}");
    assert!(reasons.contains(&Reason::Consequence { n: 1, only: false }), "{reasons:?}");
    assert_eq!(
        a.consequence_line().as_deref(),
        Some(
            "not accepted: 1 observer(s)\n  0 with differences only in entities holding a \
             declared change (build and tests judge)\n  1 with other differences"
        )
    );
}

/// §7.4 `consequence`'s `only` beside notes made findings
/// (`--strict-names`): a reason other than `tier_rule`, so `only` is
/// false although the shard says `consequence_only`.
#[test]
fn s7_4_only_is_false_beside_notes() {
    let mut r = Report::new(header(vec![], 1), &Declared::none());
    r.strict_names();
    let s = super::with_notes(with_consequences(1, &[5], &[], 1, true), &[1]);
    r.add(&s.observer, b"/s/main.cpp", Some(&s), MAP_OK);
    let a = r.acceptance();
    let reasons = &a.observers[0].reasons;
    assert!(reasons.iter().any(|r| matches!(r, Reason::Notes { .. })), "{reasons:?}");
    assert!(reasons.contains(&Reason::Consequence { n: 1, only: false }), "{reasons:?}");
    // The same shard without the note: `only`.
    let mut r = Report::new(header(vec![], 1), &Declared::none());
    r.strict_names();
    let s = with_consequences(1, &[5], &[], 1, true);
    r.add(&s.observer, b"/s/main.cpp", Some(&s), MAP_OK);
    assert!(
        r.acceptance().observers[0].reasons.contains(&Reason::Consequence { n: 1, only: true })
    );
}
