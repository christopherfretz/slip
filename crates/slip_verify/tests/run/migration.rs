//! D-1 acceptance uses the exact report comparison and the site's readers.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::FileRef;
use slip_model::agreement::{How, Named, Use};
use slip_model::digests::GroupClass;
use slip_model::overlay::{
    Content, Obligation, Overlay, OverlayFile, OverlaySpan, ResidueSite, SpellingRole,
};
use slip_model::ownership::Pending;
use slip_model::relaxed::{Accepted, ChangedSite};
use slip_model::spellings::{Failed, Span, Spellings};
use slip_model::verdict::{Finding, VerdictKind};
use slip_verify::ownership::OwnershipFoldResult;
use slip_verify::run::migration::{
    CandidateReading, CandidateSite, JudgeInput, MigrationReason, MigrationTier, MigrationVerdict,
    OrdinarySlots, PhysicalSite, SiteAnswer, SlotUse,
};

use super::{
    Declared, Digest, FindingKind, MAP_OK, Phase, Report, RunVerdict, Shard, Status, d,
    existing_declared, existing_report, existing_shard, finding, header, json, key, mismatch,
    tier_shard, unparsed_shard, verified,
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
    report.set_pattern_premise(closed_world);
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

/// Adds `shard` with the reader's map shard, whose inputs were `original`,
/// each a file of its own.
fn add_from(report: &mut Report, position: u64, mut shard: Shard, original: &[&OverlayFile]) {
    shard.binding.as_mut().unwrap().overlay = Some(IMAGE);
    let mut pre = shard.clone();
    (pre.phase, pre.round, pre.binding, pre.verdict) = (Phase::Map, 0, None, None);
    let input = |f: &&OverlayFile| FileRef {
        path: f.path.clone(),
        size: f.pre.size,
        content: f.pre.content,
    };
    pre.inputs = Some(original.iter().map(input).collect());
    report.add_unchanged_with_job_at(position, &shard.observer, MAIN, Some(&shard), MAP_OK, &pre);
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
    site.ordinary = Some(OrdinarySlots {
        lo: 5,
        hi: 7,
        indices: indices.iter().copied().collect(),
        also: BTreeSet::new(),
    });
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
    // Neighbours are one span.
    let runs = held.chunk_by(|a, b| a + 1 == *b);
    shard.spellings = Some(Spellings {
        seen,
        held: runs.map(|run| Span { first: run[0], count: run.len() as u64 }).collect(),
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

/// WP-264, WP-609 (spec/migrate.md §8 step 2): the gate reverts the unit that
/// holds a key only for a `mismatch` reader's listed definite finding. An
/// indeterminate one names no key there. This test goes through
/// `Report::add_at`, where the report builds the gate's keys.
#[test]
fn wp264_report_names_a_brought_unit_only_by_a_definite_finding() {
    let keys_of = |findings: Vec<_>| {
        let mut report = report(false, false);
        add_parse(&mut report, 0, mismatch(1, findings));
        add_bound(&mut report, 1, verified(2));
        report.migration_finding_keys().remove(&d(1)).unwrap_or_default()
    };
    for kind in INDETERMINATE {
        let keys = keys_of(vec![finding(kind, 3, "/s/shared.h", "brought")]);
        assert!(keys.is_empty(), "{kind:?} names no unit for the revert: {keys:?}");
    }
    for kind in DEFINITE {
        let keys = keys_of(vec![
            one_sided(finding(kind, 3, "/s/shared.h", "brought")),
            finding(FindingKind::Indeterminate, 4, "/s/shared.h", "unknown"),
            finding(FindingKind::DerivedIndeterminate, 5, "/s/shared.h", "S<int>"),
        ]);
        assert_eq!(keys, [key(3)].into(), "{kind:?} names its unit, nothing else does");
    }
}

/// The kinds that say that something changed (`spec/migrate.md` §8).
const DEFINITE: [FindingKind; 6] = [
    FindingKind::Changed,
    FindingKind::Removed,
    FindingKind::Added,
    FindingKind::DerivedChanged,
    FindingKind::DerivedOnlyPre,
    FindingKind::DerivedOnlyPost,
];
/// The kinds that say that something was not recorded.
const INDETERMINATE: [FindingKind; 2] =
    [FindingKind::Indeterminate, FindingKind::DerivedIndeterminate];

/// A one-sided derived finding has one unit only.
fn one_sided(mut finding: Finding) -> Finding {
    match finding.kind {
        FindingKind::DerivedOnlyPre => finding.post = None,
        FindingKind::DerivedOnlyPost => finding.pre = None,
        _ => {}
    }
    finding
}

/// The report read its one shard as a comparison, and did not refuse the
/// shard as one that disagrees with itself.
fn assert_compared(report: &Report) {
    let json = report.to_json();
    let observers = json.get("observers").unwrap();
    assert_eq!(observers.get("mismatch").unwrap().as_u64(), Some(1));
}

/// WP-609: the gate rejects by every kind that says that something changed,
/// also when the finding is on an operand or a substitution unit, whose name
/// is no entity's. It rejects by no kind that says that something was not
/// recorded, and then the report names what was not. A changed row that the
/// reader's own tier accepted at its site does not reject either, also when
/// the run has no outcome, as here where a closed world is asked for and
/// another reader is missing.
#[test]
fn wp609_the_gate_rejects_every_changed_row_and_names_the_others() {
    use slip_model::Counter;
    use slip_verify::run::SITES_ACCEPTED_COUNTER;
    let judge = |findings: Vec<Finding>, waived: bool| {
        let mut report = report(waived, false);
        let mut shard = mismatch(1, findings);
        if waived {
            shard.by_outcome = tier_shard(1, 1, true).by_outcome;
            for name in ["verify.outcome.waived", SITES_ACCEPTED_COUNTER] {
                shard.counters.push(Counter { name: name.to_owned(), value: 1 });
            }
            shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
        }
        add_parse(&mut report, 0, shard);
        assert_compared(&report);
        let rejected = report.migration_definite_rejections().rejected.contains(&d(1));
        (rejected, report.migration_reader_findings().remove(&d(1)))
    };
    for kind in DEFINITE {
        for name in ["f<int>", "f<int>::<operands>", "<substitution>"] {
            let row = one_sided(finding(kind, 3, "/s/shared.h", name));
            assert!(judge(vec![row], false).0, "{kind:?} on {name}");
        }
    }
    let accepted = finding(FindingKind::DerivedChanged, 3, "/s/shared.h", "f<int>");
    assert!(!judge(vec![accepted], true).0, "accepted at its site");
    for kind in INDETERMINATE {
        let row = finding(kind, 3, "/s/shared.h", "f<int>");
        let other = finding(kind, 4, "/s/shared.h", "f<char>");
        let (rejected, found) = judge(vec![row.clone(), other], false);
        assert!(!rejected, "{kind:?} is evidence");
        let found = found.expect("the reader is not verified");
        assert_eq!(found.kinds.into_values().collect::<Vec<_>>(), [2]);
        assert_eq!(found.causes.into_values().sum::<u64>(), 2);
        let changed = finding(FindingKind::DerivedChanged, 4, "/s/shared.h", "g<int>");
        assert!(judge(vec![changed, row], false).0, "a changed row beside {kind:?}");
    }
}

/// WP-609: an indeterminate row rejects if verify counted its recorded part
/// as different, and the report names that apart from the changed rows. The
/// count decides, not the digests of the row: a row of one image has two
/// different ones as well. A shard whose own tier waived the row has none.
#[test]
fn wp609_the_gate_rejects_a_recorded_part_that_differs() {
    use slip_model::Counter;
    use slip_verify::run::RECORDED_PART_COUNTER;
    for kind in INDETERMINATE {
        for (differs, waived, rejects) in
            [(0, false, false), (1, false, true), (1, true, false), (0, true, false)]
        {
            // This tier waives a derived row only.
            if waived && kind == FindingKind::Indeterminate {
                continue;
            }
            let mut shard = mismatch(1, vec![finding(kind, 3, "/s/shared.h", "f<int>")]);
            if waived {
                shard.by_outcome = tier_shard(1, 1, true).by_outcome;
                shard.counters.push(Counter { name: "verify.outcome.waived".into(), value: 1 });
            }
            if differs > 0 {
                let name = RECORDED_PART_COUNTER.to_owned();
                shard.counters.push(Counter { name, value: differs });
                shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
            }
            // Waived in a run without an outcome: the tier is the reader's own.
            let mut report = report(waived, false);
            add_parse(&mut report, 0, shard);
            assert_compared(&report);
            let case = format!("{kind:?}, {differs} differ, waived {waived}");
            let rejected = report.migration_definite_rejections().rejected.contains(&d(1));
            assert_eq!(rejected, rejects, "{case}");
            let found = report.migration_reader_findings().remove(&d(1));
            let named = found.is_some_and(|f| f.kinds.contains_key("recorded_part_differs"));
            assert_eq!(named, rejects, "{case}");
        }
    }
}

/// WP-794: a reader is listed for its equal undecided rows only if they are all
/// that speaks against it, and it stays unaccepted all the same. Each case adds
/// or takes away one thing.
#[test]
fn wp794_a_reader_of_equal_undecided_rows_is_listed_and_not_accepted() {
    use slip_model::Counter;
    use slip_verify::run::acceptance::Tier;
    use slip_verify::run::{EQUAL_UNDECIDED_COUNTER, RECORDED_PART_COUNTER};
    let row = || finding(FindingKind::DerivedIndeterminate, 3, "/s/shared.h", "f<int>");
    let shard = |counters: &[(&str, u64)]| {
        let mut shard = mismatch(1, vec![row()]);
        let more = counters.iter().map(|&(name, value)| Counter { name: name.to_owned(), value });
        shard.counters.extend(more);
        shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
        shard
    };
    let listed = |closed_world, residue, shard| {
        let mut report = report(closed_world, residue);
        add_parse(&mut report, 0, shard);
        let tiers: Vec<_> = report.acceptance().observers.iter().map(|o| o.tier).collect();
        (report.migration_undecided().remove(&d(1)).map(|rows| rows.equal), tiers)
    };
    let refused = ("verify.outcome.refused.r3", 1);
    let equal = (EQUAL_UNDECIDED_COUNTER, 1);
    let kept = vec![Tier::NotAccepted];
    assert_eq!(listed(false, false, shard(&[refused, equal])), (Some(1), kept.clone()));
    let recorded = (RECORDED_PART_COUNTER, 1);
    let not_whole = ("verify.outcome.refused.r5", 1);
    let none = [
        ("the count is missing", listed(false, false, shard(&[refused]))),
        ("a set or a table is not whole", listed(false, false, shard(&[not_whole]))),
        ("a recorded part differs", listed(false, false, shard(&[refused, equal, recorded]))),
        // The other reader of the two is missing.
        ("no closed world", listed(true, false, shard(&[refused, equal]))),
        ("not parsed", listed(false, false, unparsed_shard(1, Status::Diagnosed, "no"))),
    ];
    for (what, found) in none {
        assert_eq!(found, (None, kept.clone()), "{what}");
    }
    // An accepted reader is in no need of it.
    let waived = listed(false, false, tier_shard(1, 1, true));
    assert_eq!(waived, (None, vec![Tier::ByOutcome]));
}

/// WP-952: a reader is refused by its rows only if nothing else speaks against it that no
/// row shows. Each case adds one thing.
#[test]
fn wp952_a_reader_is_refused_by_rows_only_if_these_show_all() {
    use slip_model::Counter;
    use slip_verify::run::{CONSEQUENCE_COUNTER, STRING_QUALIFIED_COUNTER};
    let by_rows = |(closed_world, residue), names: &[&str]| {
        let row = finding(FindingKind::DerivedIndeterminate, 3, "/s/shared.h", "f<int>");
        let mut shard = mismatch(1, vec![row]);
        let more = names.iter().map(|&name| Counter { name: name.to_owned(), value: 1 });
        shard.counters.extend(more);
        shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
        let mut report = report(closed_world, residue);
        add_parse(&mut report, 0, shard);
        report.migration_refused_by_rows().contains(&d(1))
    };
    let (world, rule) = ((false, false), "verify.outcome.refused.r3");
    assert!(by_rows(world, &[rule]));
    // A finding that follows from another one is written too.
    assert!(by_rows(world, &[rule, CONSEQUENCE_COUNTER]));
    for (what, world, names) in [
        ("a set or a table is not whole", world, vec!["verify.outcome.refused.r5"]),
        ("the inputs differ", world, vec!["verify.outcome.refused.inputs"]),
        ("a string changed", world, vec![rule, STRING_QUALIFIED_COUNTER]),
        ("a file with residue", (false, true), vec![rule]),
        // The other reader of the two is missing.
        ("no closed world", (true, false), vec![rule]),
    ] {
        assert!(!by_rows(world, &names), "{what}");
    }
    let mut report = report(false, false);
    add_parse(&mut report, 0, tier_shard(1, 1, true));
    add_parse(&mut report, 1, unparsed_shard(2, Status::Diagnosed, "no"));
    assert!(report.migration_refused_by_rows().is_empty());
}

/// WP-799: the class of a row that differs is the least of its places in both
/// images, over all readers. Two readers have the same row here; the class is
/// that of the first.
#[test]
fn a_row_that_differs_is_classed_by_all_of_its_places() {
    use slip_model::Counter;
    use slip_model::differing::{DifferingRow, HolderKind, RowHolder, RowSites};
    use slip_verify::run::RECORDED_PART_COUNTER;
    use slip_verify::run::migration::RowClass;
    let at =
        |kind, unit, line| RowHolder { kind, units: vec![d(unit)], file: b"/s/a.h".to_vec(), line };
    let sites =
        |holders: &[RowHolder]| Some(RowSites { holders: holders.to_vec(), ..RowSites::default() });
    let judged = |mine: [Option<RowSites>; 2], other: [Option<RowSites>; 2], alone: bool| {
        let mut report = report(false, false);
        for (at, [pre, post]) in (0..).zip([mine, other]) {
            let kind = FindingKind::DerivedChanged;
            let mut found = vec![finding(kind, 3, "/s/shared.h", "f<int>")];
            if !alone {
                found.insert(0, finding(FindingKind::Changed, 4, "/s/shared.h", "g()"));
            }
            let mut shard = mismatch(at + 1, found);
            let refused = ["verify.outcome.refused.r3", RECORDED_PART_COUNTER];
            shard.counters.extend(refused.map(|name| Counter { name: name.to_owned(), value: 1 }));
            shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
            shard.differing_rows = alone.then(|| {
                let (file, name) = (b"/s/shared.h".to_vec(), "f<int>".to_owned());
                vec![DifferingRow { key: key(3), kind, assertion: false, file, name, pre, post }]
            });
            add_parse(&mut report, at.into(), shard);
        }
        // Whatever the class, this alone accepts nothing.
        assert!(report.migration_definite_rejections().rejected.contains(&d(1)));
        report.migration_undecided().remove(&d(1)).map(|found| {
            assert_eq!((found.equal, found.rows()), (0, 1));
            let [ref row] = found.differing[..] else { panic!("{found:?}") };
            (row.class, row.line, row.further, row.why.clone())
        })
    };
    let here = at(HolderKind::Compiled, 7, 1);
    let not = at(HolderKind::NotCompiled, 8, 2);
    let class = at(HolderKind::Class, 9, 3);
    let one = |holders: &[RowHolder]| [sites(holders), None];
    let nobody = || one(&[at(HolderKind::Compiled, 6, 9)]);
    let known = |class, line| Some((class, line, false, String::new()));
    assert_eq!(
        judged(one(std::slice::from_ref(&here)), nobody(), true),
        known(RowClass::Compiled, 1)
    );
    let both = one(&[here.clone(), class.clone()]);
    assert_eq!(judged(both, nobody(), true), known(RowClass::Class, 3));
    let all = [here.clone(), not.clone(), class];
    assert_eq!(judged(one(&all), nobody(), true), known(RowClass::NotCompiled, 2));
    // The place that counts is in the other image.
    let split = [sites(std::slice::from_ref(&here)), sites(std::slice::from_ref(&not))];
    assert_eq!(judged(split, nobody(), true), known(RowClass::NotCompiled, 2));
    // Another reader compiles the function of that place, not of any place.
    let other = || one(&[at(HolderKind::Compiled, 8, 5)]);
    assert_eq!(
        judged(one(std::slice::from_ref(&not)), other(), true),
        known(RowClass::OtherReader, 2)
    );
    // No record says whether the function of a place is compiled. One that is
    // known not to be is worse. The place can be outside of the function's body, so
    // another reader that compiles the function does not say it either.
    let open = at(HolderKind::NotRecorded, 8, 4);
    let judge = |holders: &[RowHolder], other| judged(one(holders), other, true);
    assert_eq!(judge(&[here.clone(), open.clone()], nobody()), known(RowClass::NotKnown, 4));
    let never = at(HolderKind::NotCompiled, 10, 6);
    assert_eq!(judge(&[never, open.clone()], nobody()), known(RowClass::NotCompiled, 6));
    assert_eq!(judge(std::slice::from_ref(&open), other()), known(RowClass::NotKnown, 4));
    // One that this reader does not use can be compiled by one that does.
    assert_eq!(judge(std::slice::from_ref(&not), one(&[open])), known(RowClass::NotKnown, 2));
    // One image does not know its places.
    let unknown = Some(RowSites { unknown: "place/none".into(), ..RowSites::default() });
    let found = judged([sites(std::slice::from_ref(&here)), unknown], other(), true);
    assert_eq!(found, Some((RowClass::Unknown, 0, false, "place/none".into())));
    // One image is enough to mark the row.
    let further =
        Some(RowSites { further: true, holders: vec![here.clone()], ..RowSites::default() });
    for before in [None, sites(&[here])] {
        let found = judged([before, further.clone()], other(), true);
        assert_eq!(found, Some((RowClass::Compiled, 1, true, String::new())));
    }
    // A direct difference beside it: the walk lists no row.
    assert_eq!(judged(nobody(), nobody(), false), None);
}

/// WP-799: a reader that anything else in the report speaks against is not
/// listed with its rows. What bars the image and not the reader (a stale row, a
/// failed spelling, a pending owner) is the gate's.
#[test]
fn what_else_speaks_against_a_reader_bars_its_rows() {
    use slip_model::Counter;
    use slip_model::differing::{DifferingRow, HolderKind, RowHolder, RowSites};
    use slip_verify::run::{CONSEQUENCE_COUNTER, STRING_QUALIFIED_COUNTER};
    let listed = |residue, more: Option<&str>| {
        let mut report = report(false, residue);
        for reader in [1, 2] {
            let kind = FindingKind::DerivedChanged;
            let mut shard = mismatch(reader, vec![finding(kind, 3, "/s/shared.h", "f<int>")]);
            let names = ["verify.outcome.refused.r3"].into_iter().chain(more);
            shard.counters.extend(names.map(|name| Counter { name: name.to_owned(), value: 1 }));
            shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
            let (file, name) = (b"/s/shared.h".to_vec(), "f<int>".to_owned());
            let units = vec![d(7)];
            let place =
                RowHolder { kind: HolderKind::Compiled, units, file: file.clone(), line: 1 };
            let pre = Some(RowSites { holders: vec![place], ..RowSites::default() });
            let row =
                DifferingRow { key: key(3), kind, assertion: false, file, name, pre, post: None };
            shard.differing_rows = Some(vec![row]);
            add_parse(&mut report, u64::from(reader) - 1, shard);
        }
        report.migration_undecided().into_keys().collect::<Vec<_>>()
    };
    assert_eq!(listed(false, None), [d(1), d(2)]);
    // Both read a file with residue.
    assert_eq!(listed(true, None), []);
    for more in [CONSEQUENCE_COUNTER, STRING_QUALIFIED_COUNTER] {
        assert_eq!(listed(false, Some(more)), [], "{more}");
    }
}

/// WP-609: a definition that is not recorded completely and stands in one
/// image only is listed with its unit's key, by which the run finds the edit
/// to take back. A unit that is the same in both images is not.
#[test]
fn wp609_the_unit_of_a_definition_of_one_image_is_listed() {
    use slip_model::Counter;
    use slip_verify::run::RECORDED_PART_COUNTER;
    for before in [false, true] {
        let kind = FindingKind::DerivedIndeterminate;
        let mut one_sided = finding(kind, 3, "/s/shared.h", "hook(int)");
        *(if before { &mut one_sided.post } else { &mut one_sided.pre }) = None;
        let mut same = finding(kind, 4, "/s/shared.h", "f<int>");
        same.post = same.pre;
        let mut shard = mismatch(1, vec![one_sided.clone(), same]);
        shard.counters.push(Counter { name: RECORDED_PART_COUNTER.to_owned(), value: 1 });
        shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
        let mut report = report(false, false);
        report.enable_ladder_findings();
        add_parse(&mut report, 0, shard);
        assert_eq!(report.migration_finding_keys()[&d(1)], [key(3)].into());
        assert_eq!(report.ladder_findings(&d(1)), [one_sided]);
    }
}

#[test]
fn an_indeterminate_reader_of_a_file_counts_as_reparsed() {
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
        assert!(judged.observers[0].reasons.contains(&MigrationReason::ComparisonIncomplete));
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

/// WP-1132 (`spec/verify.md` §10.2): a reader that reads the place more than once, and there
/// named two entities, has an answer for each. One refuted reading refutes the place, and one
/// without an answer leaves it open.
#[test]
fn wp1132_every_reading_of_a_reader_has_to_confirm_a_place() {
    let key = |key| Obligation { file: 0, lo: 5, hi: 7, key: d(key) };
    let slots = [(0, SlotUse::CandidateOnly), (1, SlotUse::CandidateOnly)];
    let mut both = ordinary_site(&[(1, 0), (2, 0)], &slots);
    both.ordinary.as_mut().unwrap().also.insert((d(1), 1));
    let second = |held: &[u64], failed: &[(u64, Option<Digest>)]| {
        let mut report = report_with_spellings(false, false, vec![key(5), key(6)]);
        add_parse(&mut report, 0, with_spellings(verified(1), 2, held, failed));
        // The other reader has the first entity alone.
        add_parse(&mut report, 1, with_spellings(verified(2), 2, &[0], &[(1, Some(d(5)))]));
        report.migration_verdicts(input(std::slice::from_ref(&both))).unwrap().sites
    };
    assert_eq!(second(&[0, 1], &[]), [SiteAnswer::Confirmed]);
    assert_eq!(second(&[0], &[(1, Some(d(7)))]), [SiteAnswer::Refuted]);
    assert_eq!(second(&[1], &[(0, Some(d(7)))]), [SiteAnswer::Refuted]);
    // Also where the other reading has no answer.
    assert_eq!(second(&[], &[(1, Some(d(7)))]), [SiteAnswer::Refuted]);
    assert_eq!(second(&[], &[(0, Some(d(7)))]), [SiteAnswer::Refuted]);
    assert_eq!(second(&[0], &[]), [SiteAnswer::Unobserved]);
    assert_eq!(second(&[1], &[]), [SiteAnswer::Unobserved]);
}

/// WP-1132: the published overlay has a row for each entity of such a reader.
#[test]
fn wp1132_the_final_sites_have_every_reading() {
    let content = Content { size: 11, content: CONTENT };
    let file = OverlayFile { path: FILE.to_vec(), pre: content, post: content, spans: vec![] };
    let role = |spelling, observer| SpellingRole {
        spelling,
        observer: d(observer),
        role: 1,
        pre_lo: 5,
        pre_hi: 7,
        candidate_only: true,
    };
    let overlay = Overlay {
        edits: d(0xaa),
        files: vec![file],
        spellings: vec![5, 6]
            .into_iter()
            .map(|k| Obligation { file: 0, lo: 5, hi: 7, key: d(k) })
            .collect(),
        heads: vec![],
        spelling_roles: vec![role(0, 1), role(0, 2), role(1, 1)],
        residue: vec![],
    };
    overlay.validate().unwrap();
    let sites = slip_verify::run::migration::final_sites(&overlay).unwrap();
    let [site] = &sites[..] else { panic!("one place: {sites:?}") };
    let slots = site.ordinary.as_ref().unwrap();
    assert_eq!(slots.also, [(d(1), 1)].into());
    assert_eq!(slots.of(d(1), 0).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(slots.of(d(2), 0).collect::<Vec<_>>(), [0]);
    assert_eq!(site.readers.as_ref().unwrap().len(), 2);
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
        texts: Vec::new(),
        gaps: Vec::new(),
        entity: None,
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
    // Another definite finding beside a cleared one, a derived one too
    // (WP-609): rejected.
    for kind in [FindingKind::Changed, FindingKind::DerivedChanged] {
        let other = finding(kind, 5, "/s/main.cpp", "f");
        assert_eq!(gate(vec![directive(3), other], 1, 1), (true, false));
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
    let second = finding(FindingKind::Changed, 2, "/s/shared.h", "b");
    for enabled in [false, true] {
        let mut report = report(false, false);
        if enabled {
            report.enable_ladder_findings();
        }
        // WP-609: a changed derived row is definite too.
        let derived = finding(FindingKind::DerivedChanged, 3, "/s/shared.h", "c");
        let definite = vec![first.clone(), second.clone(), derived];
        let mut findings = definite.clone();
        findings.push(finding(FindingKind::Indeterminate, 6, "/s/shared.h", "f"));
        add_parse(&mut report, 0, mismatch(1, findings));
        let evidence = vec![
            finding(FindingKind::Indeterminate, 5, "/s/shared.h", "e"),
            finding(FindingKind::DerivedIndeterminate, 4, "/s/shared.h", "d"),
        ];
        add_parse(&mut report, 1, mismatch(2, evidence));
        assert_eq!(report.migration_finding_keys()[&d(1)], [key(1), key(2), key(3)].into());
        assert!(report.ladder_findings(&d(2)).is_empty());
        assert_eq!(report.ladder_findings(&d(1)), if enabled { definite.as_slice() } else { &[] });
    }
}

/// The bytes of an edited file in the original and in the image.
const BOTH: [Option<Content>; 2] = [
    Some(Content { size: 10, content: CONTENT }),
    Some(Content { size: 10, content: Digest([0xcd; 32]) }),
];
/// Bytes that neither has.
const OTHER: Option<Content> = Some(Content { size: 10, content: Digest([0xee; 32]) });

/// Readers 1 and 2 read one kept name of an unedited file. Reader 1 finds
/// what the image expects and reader 2 something else. Reader 2 reads a
/// second file, `reads[0]` in the original and `reads[1]` in the image, if any.
/// The file is `extra` in the image and, unless it is `known`, has no identity,
/// as if the image created it.
fn shared_kept_name(extra: Content, known: bool, reads: [Option<Content>; 2]) -> Report {
    kept_name_asked_of(vec![], extra, known, reads)
}

fn kept_name_asked_of(
    spelling_roles: Vec<SpellingRole>,
    extra: Content,
    known: bool,
    reads: [Option<Content>; 2],
) -> Report {
    let mut report = Report::new(header(vec![], 2), &Declared::none());
    report.enable_migration_verdicts();
    report.migration_edits(false);
    let content = Content { size: 10, content: CONTENT };
    let shared = OverlayFile { path: FILE.to_vec(), pre: content, post: content, spans: vec![] };
    let extra = OverlayFile { path: b"/s/z.h".to_vec(), pre: content, post: extra, spans: vec![] };
    report.overlay(
        IMAGE,
        &Overlay {
            edits: d(0xaa),
            files: vec![shared.clone(), extra.clone()],
            spellings: vec![Obligation { file: 0, lo: 5, hi: 7, key: d(5) }],
            heads: vec![],
            spelling_roles,
            residue: vec![],
        },
    );
    let mut identities = BTreeMap::from([(FILE.to_vec(), (1, 1))]);
    if known {
        identities.insert(extra.path.clone(), (1, 2));
    }
    report.identities(identities);
    let input_file = |f: &OverlayFile| FileRef {
        path: f.path.clone(),
        size: f.pre.size,
        content: f.pre.content,
    };
    let mut first = with_spellings(verified(1), 1, &[0], &[]);
    first.inputs = Some(vec![input_file(&shared)]);
    add_from(&mut report, 0, first, &[&shared]);
    let mut second = with_spellings(verified(2), 1, &[], &[(0, Some(d(6)))]);
    let [original, image] = reads.map(|bytes| {
        let second = bytes.map(|pre| OverlayFile { pre, ..extra.clone() });
        std::iter::once(shared.clone()).chain(second).collect::<Vec<_>>()
    });
    second.inputs = Some(image.iter().map(input_file).collect());
    add_from(&mut report, 1, second, &original.iter().collect::<Vec<_>>());
    report
}

#[test]
fn wp463_retired_shared_reading_requires_unchanged_inputs_and_keeps_the_other_trial() {
    for changed in [false, true] {
        let content = Content { size: 10, content: if changed { d(0xcd) } else { CONTENT } };
        let original = Content { size: 10, content: CONTENT };
        let report = shared_kept_name(content, true, [Some(original), Some(content)]);
        let mut trial = ordinary_site(&[(1, 0)], &[(0, SlotUse::CandidateOnly)]);
        trial.location.lo = 5;
        trial.location.hi = 7;
        let judge = |site: &CandidateSite| {
            report.migration_verdicts(input(std::slice::from_ref(site))).unwrap().sites[0]
        };
        // Omitting a known reader turns its answer into an unjoined
        // observation if an edit reaches it. This image's base proof says
        // that none does, whether the reader is in scope or not (WP-798).
        let expected = if changed { SiteAnswer::Unobserved } else { SiteAnswer::Confirmed };
        assert_eq!(judge(&trial), expected);
        trial.readers.as_mut().unwrap().extend_with([d(2)], CandidateReading::BaseInputs);
        assert_eq!(report.migration_base_readers().contains(&d(2)), !changed);
        assert_eq!(judge(&trial), expected);
        let refuted = CandidateReading::Answer(SiteAnswer::Refuted);
        trial.readers.as_mut().unwrap().extend_with([d(1)], refuted);
        assert_eq!(judge(&trial), SiteAnswer::Refuted);
    }
}

/// A reader that offered no key for a kept name is not asked about it when no
/// edit reaches the reader. A file that the image would create reaches every
/// reader, also one that never read it: an `#include` or `__has_include`
/// that found nothing before could find it now.
#[test]
fn wp798_a_reader_without_a_key_is_asked_only_where_an_edit_reaches_it() {
    let [same, edited] = BOTH.map(Option::unwrap);
    for (case, extra, known, reads, expected) in [
        ("nothing it reads is edited", same, true, [Some(same); 2], SiteAnswer::Confirmed),
        ("another file is edited", edited, true, [None; 2], SiteAnswer::Confirmed),
        ("a file it reads is edited", edited, true, BOTH, SiteAnswer::Unobserved),
        ("only the image parse read it", edited, true, [None, BOTH[1]], SiteAnswer::Unobserved),
        ("it read other bytes", edited, true, [None, OTHER], SiteAnswer::Unobserved),
        ("the original had other bytes", same, true, [OTHER, BOTH[0]], SiteAnswer::Unobserved),
        ("the image creates a file", edited, false, [None; 2], SiteAnswer::Unobserved),
    ] {
        let report = shared_kept_name(extra, known, reads);
        let mut site = ordinary_site(&[(1, 0)], &[(0, SlotUse::CandidateOnly)]);
        (site.location.lo, site.location.hi) = (5, 7);
        let judged = report.migration_verdicts(input(std::slice::from_ref(&site))).unwrap();
        assert_eq!(judged.sites, [expected], "{case}");
        // The report names the reader that was not asked.
        let named: Vec<_> = judged.base_readers.into_iter().collect();
        let expected = if expected == SiteAnswer::Confirmed {
            vec![(site.location, BTreeSet::from([d(2)]))]
        } else {
            vec![]
        };
        assert_eq!(named, expected, "{case}");
    }
}

/// `slip verify` without the migration's scope gives the same answer over the
/// obligations (§10.3): it leaves out the reader only where the image asks the
/// place of other readers and of nothing else, and no edit reaches the reader.
#[test]
fn wp798_an_obligation_is_not_asked_of_a_reader_that_no_edit_reaches() {
    let role = |reader: u8, candidate_only| SpellingRole {
        spelling: 0,
        observer: d(reader),
        role: SpellingRole::DEFINITION_CANDIDATES,
        pre_lo: 5,
        pre_hi: 7,
        candidate_only,
    };
    let edited = BOTH[1].unwrap();
    let first = || vec![role(1, true)];
    for (case, roles, known, reads, left_out) in [
        ("another file is edited", first(), true, [None; 2], true),
        ("a file it reads is edited", first(), true, BOTH, false),
        ("only the image parse read it", first(), true, [None, BOTH[1]], false),
        ("it read other bytes", first(), true, [None, OTHER], false),
        ("the image creates a file", first(), false, [None; 2], false),
        ("an edit needs the place too", vec![role(1, false)], true, [None; 2], false),
        ("it is asked", vec![role(1, true), role(2, true)], true, [None; 2], false),
        ("the place is asked of nobody", vec![], true, [None; 2], false),
    ] {
        let report = kept_name_asked_of(roles, edited, known, reads);
        assert_eq!(report.spellings()[0].passed(), left_out, "{case}");
        let named = report.to_json().get("spellings").and_then(|s| s.get("base_readers").cloned());
        let text = report.to_text();
        let line = text.lines().find(|line| line.starts_with("spelling base reader"));
        if left_out {
            assert_eq!(line, Some("spelling base reader /s/main.cpp obligations 1"), "{case}");
            let row = format!(
                "[{{\"observer\":\"{}\",\"main\":\"/s/main.cpp\",\"obligations\":1}}]",
                d(2)
            );
            assert_eq!(named, Some(json::parse(row.as_bytes()).unwrap()), "{case}");
        } else {
            assert_eq!((named, line), (None, None), "{case}");
        }
    }
}

/// The post-image may have stopped including an original input. In a normal
/// run withdrawal undoes all writes to the reader's files before retirement,
/// so the inconsistent evidence is given to the report itself.
#[test]
fn wp463_original_input_missing_from_post_still_counts() {
    for changed in [false, true] {
        let mut report = Report::new(header(vec![], 2), &Declared::none());
        report.enable_migration_verdicts();
        report.migration_edits(false);
        let pre = Content { size: 4, content: CONTENT };
        let post = if changed { Content { size: 4, content: d(0xcd) } } else { pre };
        let file = OverlayFile { path: b"/a.h".to_vec(), pre, post, spans: vec![] };
        report.overlay(
            IMAGE,
            &Overlay {
                edits: d(0xaa),
                files: vec![file.clone()],
                spellings: vec![],
                heads: vec![],
                spelling_roles: vec![],
                residue: vec![],
            },
        );
        report.identities(BTreeMap::from([(file.path.clone(), (1, 1))]));
        for (position, original) in [(0, &[&file][..]), (1, &[])] {
            let mut shard = verified(position as u8 + 1);
            shard.inputs = Some(vec![]);
            add_from(&mut report, position, shard, original);
        }
        let expected = if changed { vec![d(2)] } else { vec![d(1), d(2)] };
        assert_eq!(report.migration_base_readers(), expected.into_iter().collect());
    }
}

/// Equal fold counts can both omit the same reader. An unexplained discrepancy
/// cannot even identify which reader's ownership evidence went missing.
#[test]
fn wp477_both_folds_must_cover_the_selected_readers() {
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

/// WP-631 (spec/migrate.md §8): a side effect that nothing places rejects
/// its reader on its own, and the gate's record names it.
#[test]
fn wp631_an_unplaced_side_effect_rejects_its_reader() {
    let mut report = report(false, false);
    let friend = finding(FindingKind::SideEffectUnplaced, 7, "/s/dep.h", "flag(Tag)");
    add_parse(&mut report, 0, mismatch(1, vec![friend]));
    let derived = finding(FindingKind::DerivedIndeterminate, 8, "/s/dep.h", "other");
    add_parse(&mut report, 1, mismatch(2, vec![derived]));
    let definite = report.migration_definite_rejections();
    assert_eq!(definite.rejected, [d(1)].into());
    assert!(definite.nomination_only.is_empty());
    let unplaced = report.migration_unplaced();
    assert_eq!(unplaced.keys().collect::<Vec<_>>(), [&d(1)]);
    assert_eq!(unplaced[&d(1)].iter().map(|u| u.name.as_str()).collect::<Vec<_>>(), ["flag(Tag)"]);
}

/// WP-1050: a place is held once, and the verdicts of the readers that refuse it name it.
#[test]
fn wp1050_the_verdicts_of_two_readers_name_one_place() {
    let mut report = report(false, false);
    add_parse(&mut report, 0, verified(2));
    add_parse(&mut report, 1, unparsed_shard(1, Status::Diagnosed, "invalid declarator"));
    let sites = [site(&[(1, SiteAnswer::Refuted), (2, SiteAnswer::Confirmed)])];
    let judged = report.migration_verdicts(input(&sites)).unwrap();
    let places: Vec<_> =
        judged.observers.iter().map(|row| row.sites.get(&sites[0].location).unwrap()).collect();
    assert_eq!(places.len(), 2);
    assert!(std::sync::Arc::ptr_eq(places[0], places[1]), "each reader has its own copy");
}

/// WP-1050: two places of the final overlay with the same readers hold one list of them.
#[test]
fn wp1050_the_places_of_the_final_overlay_share_their_reader_list() {
    let content = Content { size: 4, content: CONTENT };
    let file = OverlayFile { path: b"/a.h".to_vec(), pre: content, post: content, spans: vec![] };
    let at = |lo| Obligation { file: 0, lo, hi: lo + 1, key: d(9) };
    let role = |spelling: u64, reader| SpellingRole {
        spelling,
        observer: d(reader),
        role: 0,
        pre_lo: spelling,
        pre_hi: spelling + 1,
        candidate_only: true,
    };
    let overlay = Overlay {
        edits: d(0xaa),
        files: vec![file],
        spellings: vec![at(0), at(1)],
        heads: vec![],
        spelling_roles: vec![role(0, 1), role(0, 2), role(1, 1), role(1, 2)],
        residue: vec![],
    };
    let sites = slip_verify::run::migration::final_sites(&overlay).unwrap();
    let [first, second] = [0, 1].map(|at: usize| sites[at].readers.as_ref().unwrap());
    assert!(first.len() == 2 && first.shares_list(second), "each place has its own list");
}
