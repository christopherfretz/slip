//! D-1 acceptance uses the exact report comparison and the site's readers.

use slip_model::FileRef;
use slip_model::agreement::{How, Named, Use};
use slip_model::digests::GroupClass;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile, OverlaySpan, ResidueSite};
use slip_model::ownership::Pending;
use slip_model::relaxed::{Accepted, ChangedSite};
use slip_model::spellings::{Failed, Span, Spellings};
use slip_model::verdict::VerdictKind;
use slip_verify::ownership::OwnershipFoldResult;
use slip_verify::run::migration::{
    CandidateReading, CandidateSite, JudgeInput, MigrationReason, MigrationTier, MigrationVerdict,
    OrdinarySlots, PhysicalSite, SiteAnswer, SlotUse,
};

use super::{
    Declared, Digest, FindingKind, MAP_OK, Report, RunVerdict, Shard, State, Status, d,
    existing_declared, existing_report, existing_shard, finding, header, key, mismatch, state,
    tier_shard, unparsed_shard, verified, wp486_tier,
};

const IMAGE: Digest = Digest([0xab; 32]);
const CONTENT: Digest = Digest([0xbc; 32]);
const FILE: &[u8] = b"/s/shared.h";
const MAIN: &[u8] = b"/s/main.cpp";

fn report(closed_world: bool, residue: bool) -> Report {
    report_with_spellings(closed_world, residue, vec![])
}

fn report_with_spellings(closed_world: bool, residue: bool, spellings: Vec<Obligation>) -> Report {
    let report = Report::new(header(vec![], 2), &Declared::none());
    with_overlay(report, closed_world, residue, spellings)
}

pub(super) fn with_overlay(
    mut report: Report,
    closed_world: bool,
    residue: bool,
    spellings: Vec<Obligation>,
) -> Report {
    report.enable_migration_verdicts();
    overlay_only(report, closed_world, residue, spellings)
}

/// [`with_overlay`] without the migration's verdicts: what a consumer
/// other than the migration builds (WP-284).
pub(super) fn overlay_only(
    mut report: Report,
    closed_world: bool,
    residue: bool,
    spellings: Vec<Obligation>,
) -> Report {
    report.set_pattern_premise(closed_world, closed_world, false);
    report.overlay(
        IMAGE,
        &Overlay {
            edits: d(0xaa),
            files: vec![OverlayFile {
                path: FILE.to_vec(),
                pre: Content { size: 10, content: CONTENT },
                post: Content { size: 11, content: d(0xcd) },
                spans: vec![OverlaySpan { pre_lo: 10, pre_hi: 10, post_lo: 10, post_hi: 11 }],
            }],
            spellings,
            heads: vec![],
            spelling_roles: Vec::new(),
            residue: if residue {
                vec![ResidueSite {
                    path: FILE.to_vec(),
                    lo: 1,
                    hi: 2,
                    expected_entities: vec![],
                    reasons: vec!["spell_rejected".to_owned()],
                    observers: vec![d(2)],
                }]
            } else {
                vec![]
            },
        },
    );
    report
}

pub(super) fn add_parse(report: &mut Report, position: u64, mut shard: Shard) {
    shard.inputs = Some(vec![FileRef { path: FILE.to_vec(), size: 11, content: d(0xcd) }]);
    add_bound(report, position, shard);
}

fn add_bound(report: &mut Report, position: u64, mut shard: Shard) {
    shard.binding.as_mut().unwrap().overlay = Some(IMAGE);
    report.add_at(position, &shard.observer, MAIN, Some(&shard), MAP_OK);
}

pub(super) fn input(sites: &[CandidateSite]) -> JudgeInput<'_> {
    let header = header(vec![], 2);
    JudgeInput {
        plan: header.plan,
        declared: header.declared,
        round: header.round,
        overlay: IMAGE,
        sites,
    }
}

fn site(readers: &[(u8, SiteAnswer)]) -> CandidateSite {
    CandidateSite {
        location: PhysicalSite { path: FILE.to_vec(), lo: 4, hi: 6, pre_content: CONTENT },
        ordinary: None,
        readers: Some(
            readers.iter().map(|&(id, answer)| (d(id), CandidateReading::Answer(answer))).collect(),
        ),
    }
}

fn ordinary_site(readers: &[(u8, usize)], indices: &[(usize, SlotUse)]) -> CandidateSite {
    let mut site = site(&[]);
    site.ordinary =
        Some(OrdinarySlots { lo: 5, hi: 7, indices: indices.iter().copied().collect() });
    site.readers =
        Some(readers.iter().map(|&(id, index)| (d(id), CandidateReading::Slot(index))).collect());
    site
}

fn with_spellings(
    mut shard: Shard,
    seen: u64,
    held: &[u64],
    failed: &[(u64, Option<Digest>)],
) -> Shard {
    shard.spellings = Some(Spellings {
        seen,
        held: held.iter().map(|&first| Span { first, count: 1 }).collect(),
        failed: failed
            .iter()
            .map(|&(index, found)| Failed { index, found, name: "name".to_owned() })
            .collect(),
        incomplete: vec![],
    });
    shard
}

#[test]
fn a_diagnosed_sole_reader_cannot_witness_a_site_in_an_independent_tu() {
    let mut report = report(false, false);
    add_parse(&mut report, 1, unparsed_shard(1, Status::Diagnosed, "invalid declarator"));
    add_parse(&mut report, 0, verified(2));
    let sites = [site(&[(1, SiteAnswer::Confirmed)])];
    let judged = report.migration_verdicts(input(&sites)).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Blinded]);
    assert_eq!(judged.unattributed, [d(1)].into());
    assert_eq!(judged.verdict, RunVerdict::NotVerified);
    assert!(judged.run_wide_failure);
    assert_eq!(judged.observers[0].observer, d(2));
    assert_eq!(judged.observers[0].tier, MigrationTier::Verified);
    assert!(judged.observers[0].sites.is_empty());
    assert_eq!(judged.observers[1].observer, d(1));
    assert_eq!(judged.observers[1].tier, MigrationTier::Unverified);
    assert_eq!(
        judged.observers[1].reasons.iter().copied().collect::<Vec<_>>(),
        [MigrationReason::NotParsed, MigrationReason::SiteBlinded],
    );
    assert!(judged.observers[1].sites.contains(&sites[0].location));

    assert_eq!(report.verdict(), RunVerdict::NotVerified);
    assert!(!report.run_wide_failure());
    assert_eq!(report.accepting_observers(), [d(2)]);
    assert!(report.to_json().get("migration_verdicts").is_none());
    let json = judged.verdicts_json();
    let rows = json.as_array().unwrap();
    assert_eq!(rows[0].get("verdict").unwrap().as_str(), Some("verified"));
    assert!(rows[0].get("reasons").unwrap().as_array().unwrap().is_empty());
    let site = &rows[1].get("sites").unwrap().as_array().unwrap()[0];
    assert_eq!(site.get("path").unwrap().as_str(), Some("/s/shared.h"));
    assert_eq!(site.get("lo").unwrap().as_u64(), Some(4));
}

#[test]
fn an_unseen_ordinary_spelling_keeps_its_file_scope() {
    let mut report =
        report_with_spellings(false, false, vec![Obligation { file: 0, lo: 5, hi: 7, key: d(5) }]);
    add_parse(&mut report, 0, unparsed_shard(1, Status::Diagnosed, "invalid declarator"));
    let mut independent = with_spellings(verified(2), 0, &[], &[]);
    independent.inputs = Some(vec![FileRef { path: MAIN.to_vec(), size: 11, content: d(0xcd) }]);
    add_bound(&mut report, 1, independent);
    let judged = report.migration_verdicts(input(&[])).unwrap();
    assert!(judged.run_wide_failure);
    assert_eq!(judged.verdict, RunVerdict::NotVerified);
    assert!(judged.observers[0].reasons.contains(&MigrationReason::Spelling));
    assert_eq!(judged.observers[1].tier, MigrationTier::Verified);
    assert!(!judged.observers[1].reasons.contains(&MigrationReason::Spelling));
}

#[test]
fn unattributed_rejections_are_counted_per_reader() {
    let mut both_unparsed = report(false, false);
    for id in [1, 2] {
        add_parse(
            &mut both_unparsed,
            u64::from(id - 1),
            unparsed_shard(id, Status::Diagnosed, "invalid declarator"),
        );
    }
    let sites = [site(&[(1, SiteAnswer::Refuted), (2, SiteAnswer::Unobserved)])];
    let judged = both_unparsed.migration_verdicts(input(&sites)).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Refuted]);
    assert_eq!(judged.unattributed, [d(2)].into());

    let mut two_mismatches = report(false, false);
    add_parse(
        &mut two_mismatches,
        0,
        mismatch(1, vec![finding(FindingKind::Changed, 3, "/s/other.h", "other")]),
    );
    add_parse(&mut two_mismatches, 1, tier_shard(2, 1, false));
    let judged = two_mismatches.migration_verdicts(input(&sites)).unwrap();
    assert_eq!(judged.unattributed, [d(1)].into());
}

/// `shard` with the findings at `marks` said to be on lookup records, and
/// `total` of them counted, as `slip verify` writes both.
fn with_lookup_records(mut shard: Shard, marks: &[u64], total: u64) -> Shard {
    shard.counters.push(slip_model::Counter {
        name: slip_verify::run::LOOKUP_RECORDS_COUNTER.to_owned(),
        value: total,
    });
    shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
    shard.blame = Some(slip_model::verdict::Blame {
        classes: vec![slip_model::verdict::BlameClass { class: "a class".to_owned(), keys: 1 }],
        lookup_records: marks.to_vec(),
        ..Default::default()
    });
    shard.validate().expect("a valid shard");
    shard
}

/// WP-264 (spec/migrate.md §8 step 2): the gate reverts the unit that holds
/// a key only for a `mismatch` reader's listed definite finding: a unit of
/// the program or, since WP-609, a derived entity or an indeterminate unit.
/// A reader whose only finding on the brought unit is
/// `derived_indeterminate` or a changed lookup record names no key there, so
/// the gate freezes it and does not revert the unit.
/// This test goes through `Report::add_at`, where the report builds the
/// gate's keys.
#[test]
fn wp264_report_names_a_brought_unit_only_by_a_definite_finding() {
    let keys_of = |findings: Vec<_>, records: &[u64]| {
        let mut report = report(false, false);
        let shard = with_lookup_records(mismatch(1, findings), records, records.len() as u64);
        add_parse(&mut report, 0, shard);
        add_bound(&mut report, 1, verified(2));
        report.migration_finding_keys().remove(&d(1)).unwrap_or_default()
    };
    for (kind, records) in
        [(FindingKind::DerivedIndeterminate, &[][..]), (FindingKind::DerivedChanged, &[0])]
    {
        let keys = keys_of(vec![finding(kind, 3, "/s/shared.h", "brought")], records);
        assert!(keys.is_empty(), "{kind:?} names no unit for the revert: {keys:?}");
    }
    for kind in [
        FindingKind::Changed,
        FindingKind::Removed,
        FindingKind::Added,
        FindingKind::DerivedChanged,
        FindingKind::DerivedOnlyPre,
        FindingKind::DerivedOnlyPost,
        FindingKind::Indeterminate,
    ] {
        let mut named = finding(kind, 3, "/s/shared.h", "brought");
        match kind {
            FindingKind::DerivedOnlyPre => named.post = None,
            FindingKind::DerivedOnlyPost => named.pre = None,
            _ => {}
        }
        let mut findings = vec![
            named,
            finding(FindingKind::DerivedChanged, 5, "/s/shared.h", "S<int>::<operands>"),
            finding(FindingKind::DerivedIndeterminate, 4, "/s/shared.h", "unknown"),
        ];
        findings.sort_by_key(|f| (f.kind.rank(), f.key));
        let record = findings.iter().position(|f| f.key == Some(key(5))).unwrap();
        let keys = keys_of(findings, &[record as u64]);
        assert_eq!(keys, [key(3)].into(), "{kind:?} names its unit, nothing else does");
    }
}

/// WP-609: a changed lookup record does not reject by itself, and nothing
/// but the shard's own word makes a row one: with the marks or the count
/// missing, or the two in disagreement, every row is an entity's.
#[test]
fn the_gate_exempts_only_the_lookup_records_the_shard_counts_and_marks() {
    let row = |k| finding(FindingKind::DerivedChanged, k, "/s/shared.h", "S<int>");
    let gate = |shard: Shard| {
        let mut report = report(false, false);
        add_parse(&mut report, 0, shard);
        let out = report.migration_definite_rejections();
        assert!(out.nomination_only.is_empty());
        out.rejected.contains(&d(1))
    };
    let two = || mismatch(1, vec![row(3), row(4)]);
    assert!(!gate(with_lookup_records(two(), &[0, 1], 2)), "two lookup records");
    assert!(gate(with_lookup_records(two(), &[1], 1)), "an entity beside a lookup record");
    assert!(gate(two()), "an older shard says nothing");
    let mut unmarked = with_lookup_records(two(), &[], 2);
    assert!(gate(unmarked.clone()), "counted, not marked");
    unmarked.blame = None;
    assert!(gate(unmarked), "counted, no section");
    let mut uncounted = with_lookup_records(two(), &[0, 1], 2);
    uncounted.counters.retain(|c| c.name != slip_verify::run::LOOKUP_RECORDS_COUNTER);
    assert!(gate(uncounted), "marked, not counted");
    assert!(gate(with_lookup_records(two(), &[0, 1], 1)), "more marks than counted");
    // The limit cut the third finding: only the counter says what it is.
    let cut = |records| {
        let mut shard = mismatch(1, vec![row(3), row(4)]);
        for name in ["verify.findings", "verify.findings.derived_changed"] {
            shard.counters.iter_mut().find(|c| c.name == name).unwrap().value = 3;
        }
        shard.verdict.as_mut().unwrap().total = 3;
        with_lookup_records(shard, &[0, 1], records)
    };
    assert!(!gate(cut(3)), "the finding not listed is a lookup record");
    assert!(gate(cut(2)), "the finding not listed is an entity's");
}

/// WP-609: a unit the digest does not cover rejects its reader, unless the
/// reader's own outcome tier waived its rows. An unparsed reader voids the
/// tier for a closed-world run; that is no evidence against this one.
#[test]
fn the_gate_rejects_an_indeterminate_unit_that_no_tier_waived() {
    let gate = |shard: Shard, closed: bool| {
        let mut report = report(closed, false);
        add_parse(&mut report, 0, shard);
        if closed {
            add_parse(&mut report, 1, unparsed_shard(2, Status::Diagnosed, "invalid declarator"));
        } else {
            add_bound(&mut report, 1, verified(2));
        }
        let out = report.migration_definite_rejections();
        assert!(out.nomination_only.is_empty());
        out.rejected.contains(&d(1))
    };
    let row = |kind| mismatch(1, vec![finding(kind, 3, "/s/shared.h", "unknown")]);
    for closed in [false, true] {
        assert!(gate(row(FindingKind::Indeterminate), closed), "closed world: {closed}");
        assert!(!gate(row(FindingKind::DerivedIndeterminate), closed), "closed world: {closed}");
        // A shard whose section and counters disagree is `failed`, which the
        // gate does not read: this one has to be a `mismatch`.
        let waived = wp486_tier(1, 0, 0, 1);
        assert_eq!(state(Some(&waived), MAP_OK), State::Mismatch);
        assert_eq!(waived.verdict.as_ref().unwrap().findings[0].kind, FindingKind::Indeterminate);
        assert!(!gate(waived, closed), "closed world: {closed}");
    }
    // The same row in a reader whose image is its pre-image says nothing:
    // a frozen reader keeps it. A changed unit is one there too.
    for (kind, rejected) in [(FindingKind::Indeterminate, false), (FindingKind::Changed, true)] {
        let mut report = report(false, false);
        let mut shard = row(kind);
        shard.inputs = Some(vec![FileRef { path: b"/s/other.h".to_vec(), size: 1, content: d(9) }]);
        add_bound(&mut report, 0, shard);
        add_bound(&mut report, 1, verified(2));
        let out = report.migration_definite_rejections();
        assert_eq!(out.rejected.contains(&d(1)), rejected, "{kind:?}");
    }
}

#[test]
fn migration_file_readers_preserve_indeterminate_outcomes() {
    let mut report = report(false, false);
    add_parse(
        &mut report,
        0,
        mismatch(1, vec![finding(FindingKind::Indeterminate, 3, "/s/shared.h", "unknown")]),
    );
    add_bound(&mut report, 1, verified(2));
    let judged = report.migration_verdicts(input(&[])).unwrap();
    assert!(judged.unattributed.is_empty());
    assert!(judged.reparsed_file(FILE, [d(1)].into_iter()));
    assert_eq!(report.migration_file_readers(FILE).collect::<Vec<_>>(), [d(1)]);
}

#[test]
fn every_reader_is_vetoed_when_a_shared_site_is_blinded_or_refuted() {
    let mut report = report(false, false);
    add_parse(&mut report, 0, verified(2));
    add_parse(&mut report, 1, unparsed_shard(1, Status::Diagnosed, "invalid declarator"));
    for (failed, reason) in [
        (SiteAnswer::Blinded, MigrationReason::SiteBlinded),
        (SiteAnswer::Refuted, MigrationReason::SiteRefuted),
    ] {
        let sites = [site(&[(1, failed), (2, SiteAnswer::Confirmed)])];
        let judged = report.migration_verdicts(input(&sites)).unwrap();
        assert_eq!(judged.sites, [failed]);
        for row in judged.observers {
            assert_eq!(row.tier, MigrationTier::Unverified);
            assert!(row.reasons.contains(&reason));
            assert!(row.sites.contains(&sites[0].location));
        }
    }
}

#[test]
fn incomplete_closed_world_cannot_relabel_a_comparison_or_an_outcome() {
    for clean in [verified(2), tier_shard(2, 1, true)] {
        let sites = [site(&[(2, SiteAnswer::Confirmed)])];
        let mut closed = report(true, false);
        add_parse(&mut closed, 0, clean.clone());
        add_parse(&mut closed, 1, unparsed_shard(1, Status::Diagnosed, "invalid declarator"));
        let judged = closed.migration_verdicts(input(&sites)).unwrap();
        assert_eq!(judged.sites, [SiteAnswer::Confirmed]);
        assert_eq!(judged.observers[0].tier, MigrationTier::Unverified);
        assert!(judged.observers[0].reasons.contains(&MigrationReason::OpenWorldEvidenceMissing));
        assert!(judged.run_wide_failure);

        let expected = if clean.by_outcome.is_some() {
            MigrationTier::VerifiedByOutcome
        } else {
            MigrationTier::Verified
        };
        let mut open = report(false, false);
        add_parse(&mut open, 0, clean);
        add_parse(&mut open, 1, unparsed_shard(1, Status::Diagnosed, "invalid declarator"));
        let judged = open.migration_verdicts(input(&sites)).unwrap();
        assert_eq!(judged.observers[0].tier, expected);
    }
}

#[test]
fn unknown_reader_scope_and_foreign_image_veto_acceptance() {
    let mut report = report(false, false);
    add_parse(&mut report, 0, verified(1));
    add_parse(&mut report, 1, verified(2));
    let mut unknown = site(&[(1, SiteAnswer::Confirmed)]);
    unknown.readers = None;
    let unknown = [unknown];
    let known = [site(&[(1, SiteAnswer::Confirmed)])];
    for input in [input(&unknown), JudgeInput { overlay: d(0xff), ..input(&known) }] {
        let judged = report.migration_verdicts(input).unwrap();
        assert_eq!(judged.verdict, RunVerdict::NotVerified);
        assert!(judged.run_wide_failure);
        assert_eq!(judged.sites, [SiteAnswer::Unobserved]);
        assert!(judged.observers.iter().all(|row| {
            row.tier == MigrationTier::Unverified
                && row.reasons.contains(&MigrationReason::Coverage)
        }));
    }
}

#[test]
fn unknown_shard_integrity_scope_does_not_become_a_local_parse_failure() {
    let mut report = report(false, false);
    add_parse(&mut report, 0, verified(2));
    report.add_failed_at(1, &d(1), MAIN, "ownership list is missing".to_owned());
    let sites = [site(&[(2, SiteAnswer::Confirmed)])];
    let judged = report.migration_verdicts(input(&sites)).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Unobserved]);
    assert_eq!(judged.observers[0].tier, MigrationTier::Unverified);
    assert!(judged.observers[0].reasons.contains(&MigrationReason::Coverage));
}

#[test]
fn a_clean_comparison_without_the_exact_file_cannot_confirm_a_candidate() {
    let mut report = report(false, false);
    let mut wrong_file = verified(1);
    wrong_file.inputs = Some(vec![FileRef { path: FILE.to_vec(), size: 11, content: d(0xde) }]);
    add_bound(&mut report, 0, wrong_file);
    add_parse(&mut report, 1, verified(2));
    for readers in [vec![], vec![(1, SiteAnswer::Confirmed)]] {
        let sites = [site(&readers)];
        let judged = report.migration_verdicts(input(&sites)).unwrap();
        assert_eq!(judged.sites, [SiteAnswer::Unobserved]);
        assert_eq!(judged.observers[1].tier, MigrationTier::Verified);
        assert_eq!(judged.verdict, RunVerdict::NotVerified);
    }
}

#[test]
fn residue_vetoes_acceptance_even_where_the_comparison_was_clean() {
    let mut report = report(false, true);
    add_bound(&mut report, 0, verified(2));
    add_bound(&mut report, 1, verified(1));
    let judged = report.migration_verdicts(input(&[])).unwrap();
    assert_eq!(judged.observers[0].tier, MigrationTier::Unverified);
    assert!(judged.observers[0].reasons.contains(&MigrationReason::Residue));
    assert_eq!(judged.observers[1].tier, MigrationTier::Verified);
    assert_eq!(judged.verdict, RunVerdict::Incomplete);
}

#[test]
fn candidate_only_slots_use_each_readers_expected_key() {
    let mut report = report_with_spellings(
        false,
        false,
        vec![
            Obligation { file: 0, lo: 5, hi: 7, key: d(5) },
            Obligation { file: 0, lo: 5, hi: 7, key: d(6) },
        ],
    );
    add_parse(&mut report, 0, with_spellings(verified(1), 2, &[0], &[(1, Some(d(5)))]));
    add_parse(&mut report, 1, with_spellings(verified(2), 2, &[1], &[(0, Some(d(6)))]));
    let slots = [(0, SlotUse::CandidateOnly), (1, SlotUse::CandidateOnly)];
    let candidates = [ordinary_site(&[(1, 0), (2, 1)], &slots)];
    let judged = report.migration_verdicts(input(&candidates)).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Confirmed]);
    assert_eq!(judged.verdict, RunVerdict::Verified);
    assert!(!judged.run_wide_failure);
    assert!(judged.observers.iter().all(|row| row.tier == MigrationTier::Verified));
    assert_eq!(report.verdict(), RunVerdict::NotVerified);
    assert!(report.run_wide_failure());

    let wrong_key = [ordinary_site(&[(1, 0), (2, 0)], &slots)];
    let judged = report.migration_verdicts(input(&wrong_key)).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Refuted]);
    assert_eq!(judged.verdict, RunVerdict::NotVerified);
    assert!(judged.run_wide_failure);
    assert!(judged.observers.iter().all(|row| {
        row.tier == MigrationTier::Unverified && row.reasons.contains(&MigrationReason::SiteRefuted)
    }));

    let mut wrong_range = candidates[0].clone();
    wrong_range.ordinary.as_mut().unwrap().lo += 1;
    let judged = report.migration_verdicts(input(&[wrong_range])).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Unobserved]);
    assert!(judged.observers.iter().all(|row| row.reasons.contains(&MigrationReason::Coverage)));

    let mut shared = candidates[0].clone();
    shared.ordinary.as_mut().unwrap().indices.insert(0, SlotUse::AlsoUnconditional);
    let judged = report.migration_verdicts(input(&[shared])).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Confirmed]);
    assert_eq!(judged.verdict, RunVerdict::NotVerified);
    assert!(judged.observers.iter().all(|row| {
        row.tier == MigrationTier::Unverified && row.reasons.contains(&MigrationReason::Spelling)
    }));
}

#[test]
fn an_unkeyed_ordinary_answer_does_not_confirm_or_refute_its_site() {
    let mut report =
        report_with_spellings(false, false, vec![Obligation { file: 0, lo: 5, hi: 7, key: d(5) }]);
    add_parse(&mut report, 0, with_spellings(verified(1), 1, &[], &[(0, None)]));
    add_parse(&mut report, 1, with_spellings(verified(2), 1, &[], &[]));
    let candidates = [ordinary_site(&[(1, 0)], &[(0, SlotUse::CandidateOnly)])];
    let judged = report.migration_verdicts(input(&candidates)).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Unobserved]);
    assert_eq!(judged.verdict, RunVerdict::NotVerified);
    assert_eq!(judged.observers[0].tier, MigrationTier::Unverified);
    assert!(judged.observers[0].reasons.contains(&MigrationReason::SiteUnobserved));
    assert_eq!(judged.observers[1].tier, MigrationTier::Verified);
}

#[test]
fn an_additional_post_reader_needs_its_own_expected_binding() {
    let mut report =
        report_with_spellings(false, false, vec![Obligation { file: 0, lo: 5, hi: 7, key: d(5) }]);
    add_parse(&mut report, 0, with_spellings(verified(1), 1, &[0], &[]));
    add_parse(&mut report, 1, with_spellings(verified(2), 1, &[0], &[]));
    let candidates = [ordinary_site(&[(1, 0)], &[(0, SlotUse::CandidateOnly)])];
    let judged = report.migration_verdicts(input(&candidates)).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Unobserved]);
    for row in judged.observers {
        assert_eq!(row.tier, MigrationTier::Unverified);
        assert!(row.reasons.contains(&MigrationReason::SiteUnobserved));
        assert!(row.sites.contains(&candidates[0].location));
    }
}

#[test]
fn physical_diagnostics_cover_only_exact_candidates_and_their_readers() {
    use slip_model::DiagnosticPoint;

    let obligation = Obligation { file: 0, lo: 5, hi: 7, key: d(5) };
    for (shared, offset, total, binding) in
        [(true, 6, 1, IMAGE), (false, 6, 2, IMAGE), (true, 7, 1, IMAGE), (false, 6, 1, d(20))]
    {
        let mut report = report_with_spellings(false, false, vec![obligation]);
        let mut failed = unparsed_shard(1, Status::Diagnosed, "invalid declarator");
        failed.inputs = Some(vec![FileRef { path: FILE.to_vec(), size: 11, content: d(0xcd) }]);
        failed.binding.as_mut().unwrap().overlay = Some(IMAGE);
        failed.outcome.errors = total;
        report.add_at(0, &failed.observer, MAIN, Some(&failed), MAP_OK);
        failed.binding.as_mut().unwrap().overlay = Some(binding);
        report.migration_diagnostic_points(0, &failed, &[DiagnosticPoint { input: 0, offset }]);

        let mut other = with_spellings(verified(2), u64::from(shared), &[], &[]);
        if shared {
            other = with_spellings(other, 1, &[0], &[]);
            add_parse(&mut report, 1, other);
        } else {
            other.inputs = Some(vec![FileRef { path: MAIN.to_vec(), size: 11, content: d(0xcd) }]);
            add_bound(&mut report, 1, other);
        }
        let readers = [(1, 0), (2, 0)];
        let mut candidate =
            ordinary_site(&readers[..if shared { 2 } else { 1 }], &[(0, SlotUse::CandidateOnly)]);
        // The synthetic overlay only inserts at EOF, so this is a kept range.
        candidate.location.lo = obligation.lo;
        candidate.location.hi = obligation.hi;
        let judged = report.migration_verdicts(input(&[candidate])).unwrap();
        let refuted = binding == IMAGE && offset < 7;
        assert_eq!(judged.sites, [if refuted { SiteAnswer::Refuted } else { SiteAnswer::Blinded }]);
        assert_eq!(judged.unattributed.contains(&d(1)), !refuted || total != 1);
        assert_eq!(
            judged.observers[1].tier,
            if shared { MigrationTier::Unverified } else { MigrationTier::Verified }
        );
        assert_eq!(
            judged.observers[1].reasons.contains(&MigrationReason::SiteRefuted),
            shared && refuted
        );
    }
}

#[test]
fn ambiguity_notes_require_an_unchanged_primary_and_competing_declaration() {
    use slip_model::{DiagnosticPoint, MigrationDiagnostic};

    let edits = || {
        vec![
            OverlaySpan { pre_lo: 4, pre_hi: 5, post_lo: 4, post_hi: 5 },
            OverlaySpan { pre_lo: 10, pre_hi: 10, post_lo: 10, post_hi: 11 },
        ]
    };
    let point = |offset| DiagnosticPoint { input: 2, offset };
    let legacy = DiagnosticPoint { input: 1, offset: 5 };
    let outside = DiagnosticPoint { input: 0, offset: 3 };
    let diagnose = |spans, primary, candidates| {
        let mut report = Report::new(header(vec![], 2), &Declared::none());
        report.enable_migration_verdicts();
        let legacy_path = b"/s/legacy.h".to_vec();
        report.overlay(
            IMAGE,
            &Overlay {
                edits: d(0xaa),
                files: vec![
                    OverlayFile {
                        path: legacy_path.clone(),
                        pre: Content { size: 10, content: d(30) },
                        post: Content { size: 10, content: d(31) },
                        spans: vec![],
                    },
                    OverlayFile {
                        path: FILE.to_vec(),
                        pre: Content { size: 10, content: CONTENT },
                        post: Content { size: 11, content: d(0xcd) },
                        spans,
                    },
                ],
                spellings: vec![],
                spelling_roles: vec![],
                heads: vec![],
                residue: vec![],
            },
        );
        let mut failed = unparsed_shard(1, Status::Diagnosed, "ambiguous qualifier");
        let external = FileRef { path: b"/s/dep.h".to_vec(), size: 10, content: d(22) };
        let mut pre = failed.clone();
        pre.inputs = Some(vec![external.clone()]);
        failed.inputs = Some(vec![
            external,
            FileRef { path: legacy_path, size: 10, content: d(31) },
            FileRef { path: FILE.to_vec(), size: 11, content: d(0xcd) },
        ]);
        failed.binding.as_mut().unwrap().overlay = Some(IMAGE);
        failed.outcome.errors = 1;
        report.add_at(0, &failed.observer, MAIN, Some(&failed), MAP_OK);
        add_parse(&mut report, 1, verified(2));
        report.migration_diagnostics(
            0,
            &failed,
            Some(&pre),
            &[MigrationDiagnostic { primary, candidates }],
        );
        report.migration_verdicts(input(&[])).unwrap().ambiguity_candidates
    };
    let edited = point(10);
    let kept = point(6);
    assert_eq!(diagnose(edits(), kept, vec![edited, point(7)]), [(1, 10)].into());
    assert_eq!(diagnose(edits(), kept, vec![edited, outside]), [(1, 10)].into());
    assert!(diagnose(edits(), kept, vec![edited]).is_empty());
    assert!(diagnose(edits(), kept, vec![edited, point(4)]).is_empty());
    assert!(diagnose(edits(), point(4), vec![edited, outside]).is_empty());
    // Legacy changed overlays without spans do not prove that offset six
    // was unchanged, even with a real unedited candidate in another file.
    assert!(diagnose(edits(), legacy, vec![edited, outside]).is_empty());
}

#[test]
fn a_fresh_parse_is_required_for_every_reader_of_the_refolded_file() {
    let mut first = report(false, false);
    add_parse(&mut first, 0, verified(1));
    let mut failure = unparsed_shard(2, Status::Diagnosed, "second ambiguity");
    failure.inputs = Some(vec![FileRef { path: MAIN.to_vec(), size: 11, content: d(0xcd) }]);
    add_bound(&mut first, 1, failure.clone());
    let judged = first.migration_verdicts(input(&[])).unwrap();
    assert!(judged.reparsed_file(FILE, [d(1)].into_iter()));
    assert!(!judged.reparsed_file(FILE, [d(1), d(2)].into_iter()));
    assert!(!judged.reparsed_file(FILE, std::iter::empty()));

    let mut report = report(false, false);
    add_parse(&mut report, 0, verified(1));
    add_parse(&mut report, 1, failure);
    let judged = report.migration_verdicts(input(&[])).unwrap();
    // This reader was discovered in the post-image only.
    assert!(!judged.reparsed_file(FILE, [d(1)].into_iter()));
}

#[test]
fn a_verified_reader_without_post_image_scope_cannot_confirm_the_refold() {
    let mut report = report(false, false);
    add_parse(&mut report, 0, verified(1));
    let mut unscoped = verified(2);
    unscoped.inputs = None;
    add_bound(&mut report, 1, unscoped);
    let judged = report.migration_verdicts(input(&[])).unwrap();
    assert_eq!(judged.observers[1].observer, d(2));
    assert_eq!(judged.observers[1].tier, MigrationTier::Verified);
    assert!(judged.reparsed_file(FILE, [d(1)].into_iter()));
    assert!(!judged.reparsed_file(FILE, [d(1), d(2)].into_iter()));
}

#[test]
fn one_physical_point_cannot_refute_two_overlapping_candidates() {
    use slip_model::DiagnosticPoint;

    let mut report = report_with_spellings(
        false,
        false,
        vec![
            Obligation { file: 0, lo: 5, hi: 7, key: d(5) },
            Obligation { file: 0, lo: 6, hi: 8, key: d(6) },
        ],
    );
    let mut failed = unparsed_shard(1, Status::Diagnosed, "invalid declarator");
    failed.inputs = Some(vec![FileRef { path: FILE.to_vec(), size: 11, content: d(0xcd) }]);
    failed.binding.as_mut().unwrap().overlay = Some(IMAGE);
    report.add_at(0, &failed.observer, MAIN, Some(&failed), MAP_OK);
    report.migration_diagnostic_points(0, &failed, &[DiagnosticPoint { input: 0, offset: 6 }]);
    let mut independent = with_spellings(verified(2), 0, &[], &[]);
    independent.inputs = Some(vec![FileRef { path: MAIN.to_vec(), size: 11, content: d(0xcd) }]);
    add_bound(&mut report, 1, independent);

    let sites = [5, 6].map(|lo| {
        let index = (lo - 5) as usize;
        let mut candidate = ordinary_site(&[(1, index)], &[(index, SlotUse::CandidateOnly)]);
        candidate.location.lo = lo;
        candidate.location.hi = lo + 2;
        let slots = candidate.ordinary.as_mut().unwrap();
        slots.lo = lo;
        slots.hi = lo + 2;
        candidate
    });
    let judged = report.migration_verdicts(input(&sites)).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Blinded; 2]);
    assert_eq!(judged.unattributed, [d(1)].into());
    assert_eq!(judged.observers[1].tier, MigrationTier::Verified);
}

#[test]
fn a_refuted_shared_site_blinds_its_neighbour_until_the_next_image() {
    use slip_model::DiagnosticPoint;
    let obligations = vec![
        Obligation { file: 0, lo: 3, hi: 5, key: d(5) },
        Obligation { file: 0, lo: 6, hi: 8, key: d(6) },
    ];
    let sites = obligations
        .iter()
        .enumerate()
        .map(|(i, obligation)| {
            let mut candidate = ordinary_site(&[(1, i), (2, i)], &[(i, SlotUse::CandidateOnly)]);
            candidate.location.lo = obligation.lo;
            candidate.location.hi = obligation.hi;
            let slots = candidate.ordinary.as_mut().unwrap();
            slots.lo = obligation.lo;
            slots.hi = obligation.hi;
            candidate
        })
        .collect::<Vec<_>>();
    let mut first = report_with_spellings(false, false, obligations.clone());
    for (position, id) in [1, 2].into_iter().enumerate() {
        let mut failed = unparsed_shard(id, Status::Diagnosed, "invalid name");
        failed.inputs = Some(vec![FileRef { path: FILE.to_vec(), size: 11, content: d(0xcd) }]);
        failed.binding.as_mut().unwrap().overlay = Some(IMAGE);
        first.add_at(position as u64, &failed.observer, MAIN, Some(&failed), MAP_OK);
        first.migration_diagnostic_points(
            position as u64,
            &failed,
            &[DiagnosticPoint { input: 0, offset: 4 }],
        );
    }
    let checked = first.migration_verdicts(input(&sites)).unwrap();
    assert_eq!(checked.sites, [SiteAnswer::Refuted, SiteAnswer::Blinded]);
    assert!(checked.unattributed.is_empty());

    let mut second = report_with_spellings(false, false, obligations);
    for (position, id) in [1, 2].into_iter().enumerate() {
        let mut clean = with_spellings(verified(id), 2, &[], &[]);
        clean.spellings.as_mut().unwrap().held = vec![Span { first: 0, count: 2 }];
        add_parse(&mut second, position as u64, clean);
    }
    let checked = second.migration_verdicts(input(&sites)).unwrap();
    assert_eq!(checked.sites, [SiteAnswer::Confirmed, SiteAnswer::Confirmed]);
    assert!(checked.unattributed.is_empty());
}

/// 10.5: an incomplete or inconsistent input list cannot prove an observer
/// outside a failed spelling's scope.
#[test]
fn unknown_post_scope_is_vetoed_by_a_failed_spelling() {
    let mut report =
        report_with_spellings(false, false, vec![Obligation { file: 0, lo: 5, hi: 7, key: d(5) }]);
    add_parse(&mut report, 0, unparsed_shard(1, Status::Diagnosed, "invalid declarator"));
    let mut unknown = with_spellings(verified(2), 0, &[], &[]);
    unknown.inputs = None;
    add_bound(&mut report, 1, unknown);
    let judged = report.migration_verdicts(input(&[])).unwrap();
    assert!(judged.run_wide_failure);
    assert_eq!(judged.observers[1].tier, MigrationTier::Unverified);
    assert!(judged.observers[1].reasons.contains(&MigrationReason::Spelling));
}

/// A site that names a reader the report has no row for has no proven
/// scope: its other reader cannot confirm it.
#[test]
fn a_reader_missing_from_the_report_vetoes_its_site() {
    let mut report = report(false, false);
    add_parse(&mut report, 0, verified(1));
    add_parse(&mut report, 1, verified(2));
    let sites = [site(&[(1, SiteAnswer::Confirmed), (9, SiteAnswer::Confirmed)])];
    let judged = report.migration_verdicts(input(&sites)).unwrap();
    assert_eq!(judged.sites, [SiteAnswer::Unobserved]);
    assert!(judged.run_wide_failure);
    assert!(judged.observers.iter().all(|row| {
        row.tier == MigrationTier::Unverified && row.reasons.contains(&MigrationReason::Coverage)
    }));
}

/// 10.5: plan and coverage integrity remain required, so a selection short
/// of the plan cannot accept the observers it did run.
#[test]
fn a_partial_selection_vetoes_every_observer() {
    let mut report = report(false, false);
    add_parse(&mut report, 0, verified(2));
    let judged = report.migration_verdicts(input(&[])).unwrap();
    assert!(judged.run_wide_failure);
    assert!(judged.observers.iter().all(|row| {
        row.tier == MigrationTier::Unverified && row.reasons.contains(&MigrationReason::Coverage)
    }));
}

pub(super) fn rule_shard(id: u8, declared: &Declared) -> Shard {
    existing_shard(id, declared, VerdictKind::Verified, vec![], vec![])
}

fn compare_rule_shards(declared: &Declared, first: Shard, conflicts: u64) -> Vec<MigrationVerdict> {
    let mut report = with_overlay(existing_report(declared, 2), false, false, vec![]);
    add_parse(&mut report, 0, first);
    add_parse(&mut report, 1, rule_shard(2, declared));
    report.set_ownership(OwnershipFoldResult {
        folded_observers: 2,
        total_conflicts: conflicts,
        ..Default::default()
    });
    report.migration_verdicts(input(&[])).unwrap().observers
}

fn assert_observer_tiers(rows: &[MigrationVerdict], expected: [Option<MigrationReason>; 2]) {
    assert_eq!(rows.len(), expected.len());
    for (index, (row, reason)) in rows.iter().zip(expected).enumerate() {
        assert_eq!(row.observer, d(u8::try_from(index + 1).unwrap()));
        assert_eq!(row.reasons, reason.into_iter().collect());
        assert_eq!(
            row.tier,
            if reason.is_some() { MigrationTier::Unverified } else { MigrationTier::Verified },
        );
        assert!(row.sites.is_empty());
    }
}

#[test]
fn pending_ownership_vetoes_only_its_observer() {
    let declared = existing_declared(&[], &[]);
    let mut first = rule_shard(1, &declared);
    first.ownership_pending = Some(Pending {
        causes: vec!["unsupported ownership/skipped-group-reads-owned-macro".into()],
        file: FILE.to_vec(),
        line: 1,
        column: 1,
    });
    let rows = compare_rule_shards(&declared, first, 0);
    assert_observer_tiers(&rows, [Some(MigrationReason::Ownership), None]);
}

/// §9.3 (WP-290): the twin of [`pending_ownership_vetoes_only_its_observer`]
/// under a rename rule only. Section 44 is then the limit
/// `open_configuration`: the migration's verdicts read the declaration as
/// every consumer does, and no observer is vetoed.
#[test]
fn pending_ownership_under_a_rename_rule_vetoes_nothing() {
    let declared = super::acceptance::rename_declared();
    let mut first = rule_shard(1, &declared);
    first.ownership_pending = Some(Pending {
        causes: vec!["unsupported ownership/skipped-group-reads-owned-macro".into()],
        file: FILE.to_vec(),
        line: 1,
        column: 1,
    });
    let rows = compare_rule_shards(&declared, first, 0);
    assert_observer_tiers(&rows, [None, None]);
}

#[test]
fn stale_rule_use_vetoes_only_its_observer() {
    let declared = existing_declared(&[], &[]);
    let mut first = rule_shard(1, &declared);
    let uses = first.rule_use.as_mut().unwrap();
    uses.uses = vec![Use { rule: 0, via: 0, direct: 1, kept_via: 0 }];
    uses.named = vec![Named {
        how: How::Direct,
        rule: 0,
        key: d(5),
        keyed: true,
        name: "legacy::stale".into(),
    }];
    let rows = compare_rule_shards(&declared, first, 0);
    assert_observer_tiers(&rows, [Some(MigrationReason::Stale), None]);
}

#[test]
fn a_missing_kept_key_vetoes_every_observer() {
    let declared = existing_declared(&[], &[]).with_kept(vec![d(9)]).unwrap();
    let rows = compare_rule_shards(&declared, rule_shard(1, &declared), 0);
    assert_observer_tiers(&rows, [Some(MigrationReason::Stale); 2]);
}

#[test]
fn an_ownership_fold_conflict_vetoes_every_observer() {
    let declared = existing_declared(&[], &[]);
    let rows = compare_rule_shards(&declared, rule_shard(1, &declared), 1);
    assert_observer_tiers(&rows, [Some(MigrationReason::Ownership); 2]);
}

#[test]
fn unwaived_pattern_residue_vetoes_only_its_observer() {
    let declared = existing_declared(&[], &[]);
    let mut report = with_overlay(existing_report(&declared, 2), true, false, vec![]);
    let mut first = rule_shard(1, &declared);
    first.rule_use.as_mut().unwrap().uses = vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }];
    first.relaxed = Some(vec![Accepted {
        class: GroupClass::Declared,
        key: d(6),
        relaxed: d(7),
        pattern: d(8),
        changed: vec![ChangedSite { index: 0, rows: 0, flags: 0 }],
        strings: 0,
        file: FILE.to_vec(),
        name: "pattern".into(),
    }]);
    add_parse(&mut report, 0, first);
    add_parse(&mut report, 1, rule_shard(2, &declared));
    report.set_ownership(OwnershipFoldResult { folded_observers: 2, ..Default::default() });
    let judged = report.migration_verdicts(input(&[])).unwrap();
    assert_observer_tiers(&judged.observers, [Some(MigrationReason::PatternResidue), None]);
}

/// WP-255: the publication gate admits a mismatch only when every definite finding
/// is a dropped nomination Kiln clears (`verify.findings.nominations_clear`). A
/// nomination it does not clear (removed or added, an alias, witnesses reaching a
/// moved declaration, an inexact answer) is rejected like any other finding.
#[test]
fn wp255_the_gate_admits_only_cleared_dropped_nominations() {
    use slip_model::Counter;
    use slip_verify::run::{NOMINATIONS_CLEAR_COUNTER, NOMINATIONS_COUNTER};
    let directive = |k| finding(FindingKind::Changed, k, "/s/main.cpp", "<using_directive legacy>");
    let gate = |findings: Vec<_>, nominations: u64, clear: u64| {
        let mut report = report(false, false);
        let mut shard = mismatch(1, findings);
        for (name, value) in
            [(NOMINATIONS_COUNTER, nominations), (NOMINATIONS_CLEAR_COUNTER, clear)]
        {
            if value > 0 {
                shard.counters.push(Counter { name: name.to_owned(), value });
            }
        }
        shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
        add_parse(&mut report, 0, shard);
        let out = report.migration_definite_rejections();
        (out.rejected.contains(&d(1)), out.nomination_only.contains(&d(1)))
    };
    // Every definite finding a cleared dropped nomination: not rejected.
    assert_eq!(gate(vec![directive(3)], 1, 1), (false, true));
    assert_eq!(gate(vec![directive(3), directive(4)], 2, 2), (false, true));
    // A nomination Kiln does not clear: rejected.
    assert_eq!(gate(vec![directive(3)], 1, 0), (true, false));
    assert_eq!(gate(vec![directive(3), directive(4)], 2, 1), (true, false));
    // Another definite finding beside a cleared one: rejected, a derived
    // entity's as any other (WP-609).
    for kind in [
        FindingKind::Changed,
        FindingKind::DerivedChanged,
        FindingKind::DerivedOnlyPre,
        FindingKind::DerivedOnlyPost,
    ] {
        let mut other = finding(kind, 5, "/s/main.cpp", "f");
        match kind {
            FindingKind::DerivedOnlyPre => other.post = None,
            FindingKind::DerivedOnlyPost => other.pre = None,
            _ => {}
        }
        assert_eq!(gate(vec![directive(3), other], 1, 1), (true, false), "{kind:?}");
    }
}

#[test]
fn wp465_ladder_findings_retain_definite_keys_and_both_locations_only_on_request() {
    use slip_model::verdict::{Site, Where};

    let at = |column| Site {
        source: None,
        file: FILE.to_vec(),
        line: 1,
        column,
        node: "DeclRefExpr".to_owned(),
        what: "reference".to_owned(),
    };
    let mut first = finding(FindingKind::Changed, 1, "/s/shared.h", "a");
    first.location = Some(Where { pre: at(3), post: at(5) });
    let second = finding(FindingKind::DerivedChanged, 2, "/s/shared.h", "b");
    for enabled in [false, true] {
        let mut report = report(false, false);
        if enabled {
            report.enable_ladder_findings();
        }
        let definite = vec![first.clone(), second.clone()];
        let mut findings = definite.clone();
        findings.push(finding(FindingKind::DerivedChanged, 3, "/s/shared.h", "c"));
        add_parse(&mut report, 0, with_lookup_records(mismatch(1, findings), &[2], 1));
        let evidence = vec![
            finding(FindingKind::DerivedChanged, 4, "/s/shared.h", "d"),
            finding(FindingKind::DerivedIndeterminate, 5, "/s/shared.h", "e"),
        ];
        add_parse(&mut report, 1, with_lookup_records(mismatch(2, evidence), &[0], 1));
        assert_eq!(report.migration_finding_keys()[&d(1)], [key(1), key(2)].into());
        assert!(report.ladder_findings(&d(2)).is_empty());
        assert_eq!(report.ladder_findings(&d(1)), if enabled { definite.as_slice() } else { &[] });
    }
}

#[test]
fn wp463_retired_shared_reading_requires_unchanged_inputs_and_keeps_the_other_trial() {
    for changed in [false, true] {
        let mut report = Report::new(header(vec![], 2), &Declared::none());
        report.enable_migration_verdicts();
        let content = Content { size: 10, content: CONTENT };
        let shared =
            OverlayFile { path: FILE.to_vec(), pre: content, post: content, spans: vec![] };
        let extra = OverlayFile {
            path: b"/s/z.h".to_vec(),
            pre: content,
            post: if changed { Content { size: 10, content: d(0xcd) } } else { content },
            spans: vec![],
        };
        report.overlay(
            IMAGE,
            &Overlay {
                edits: d(0xaa),
                files: vec![shared.clone(), extra.clone()],
                spellings: vec![Obligation { file: 0, lo: 5, hi: 7, key: d(5) }],
                heads: vec![],
                spelling_roles: vec![],
                residue: vec![],
            },
        );
        let input_file = |f: &OverlayFile| FileRef {
            path: f.path.clone(),
            size: f.post.size,
            content: f.post.content,
        };
        let mut first = with_spellings(verified(1), 1, &[0], &[]);
        first.inputs = Some(vec![input_file(&shared)]);
        add_bound(&mut report, 0, first);
        let mut second = with_spellings(verified(2), 1, &[], &[(0, Some(d(6)))]);
        second.inputs = Some(vec![input_file(&shared), input_file(&extra)]);
        add_bound(&mut report, 1, second);
        let mut trial = ordinary_site(&[(1, 0)], &[(0, SlotUse::CandidateOnly)]);
        trial.location.lo = 5;
        trial.location.hi = 7;
        let judge = |site: &CandidateSite| {
            report.migration_verdicts(input(std::slice::from_ref(site))).unwrap().sites[0]
        };
        // Omitting a known reader would turn its answer into an unjoined
        // observation. Keep it in scope with this image's base proof.
        assert_eq!(judge(&trial), SiteAnswer::Unobserved);
        trial.readers.as_mut().unwrap().insert(d(2), CandidateReading::BaseInputs);
        assert_eq!(report.migration_base_readers().contains(&d(2)), !changed);
        assert_eq!(
            judge(&trial),
            if changed { SiteAnswer::Unobserved } else { SiteAnswer::Confirmed }
        );
        trial.readers.as_mut().unwrap().insert(d(1), CandidateReading::Answer(SiteAnswer::Refuted));
        assert_eq!(judge(&trial), SiteAnswer::Refuted);
    }
}

/// Equal fold counts can both omit the same reader. An unexplained discrepancy
/// cannot even identify which reader's ownership evidence went missing.
#[test]
fn wp477_both_folds_must_cover_the_selected_readers() {
    use std::collections::BTreeSet;
    let declared = existing_declared(&[], &[]);
    let both = BTreeSet::from([d(1), d(2)]);
    for completed in 0..=2 {
        let mut readers = with_overlay(existing_report(&declared, 2), false, false, vec![]);
        for id in 1_u8..=2 {
            let position = u64::from(id - 1);
            if position < completed {
                add_parse(&mut readers, position, rule_shard(id, &declared));
            } else {
                readers.add_failed_at(position, &d(id), MAIN, "attempts exhausted".into());
            }
        }
        readers.set_ownership(OwnershipFoldResult {
            folded_observers: completed,
            ..Default::default()
        });
        let expected = match completed {
            0 => both.clone(),
            1 => BTreeSet::from([d(2)]),
            _ => BTreeSet::new(),
        };
        assert_eq!(readers.migration_coverage(), (expected, completed == 2));
        if completed == 2 {
            readers
                .set_ownership(OwnershipFoldResult { folded_observers: 1, ..Default::default() });
            assert_eq!(readers.migration_coverage(), (both.clone(), false));
        }
    }
}
