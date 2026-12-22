//! WP-553. Route the survey and the post-image record through the
//! migration report. A group may exist without a pending finding or
//! disappear without leaving any record on the post side.
use super::*;
use slip_model::declared::Declared;
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::keys::{KeyKind, Name, Parent, Rule};
use slip_model::names::Names;
use slip_model::ownership::Pending;
use slip_model::transform::Ownership;
use slip_model::verdict::{Verdict as Section, VerdictKind};
use slip_model::{Binding, Counter, FileRef, Outcome, Phase, RuleUse, Shard, Status};
use slip_verify::ownership::OwnershipFoldResult;
use slip_verify::run::{Header, MapShard};

const IMAGE: Digest = Digest([6; 32]);
const DECLARED: Digest = Digest([9; 32]);
const PLAN: Digest = Digest([8; 32]);
const PRE: Digest = Digest([7; 32]);

fn declared() -> Declared {
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"legacy".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"acme".to_vec()),
    };
    let files = Ownership { owned: vec![b"/".to_vec()], readonly: vec![], rebuilt: vec![] };
    Declared::new(vec![rule], vec![], vec![], vec![]).unwrap().with_files(Some(files))
}

struct Reader {
    id: u8,
    kind: VerdictKind,
    /// Section 52.
    sites: Option<Digest>,
    /// Section 44.
    pending: Option<&'static str>,
}

fn shard(r: &Reader, rules: Digest) -> Shard {
    let clear = r.kind != VerdictKind::Unverifiable;
    let changed = u64::from(r.kind == VerdictKind::Mismatch);
    let shard = Shard {
        observer: Digest([r.id; 32]),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(vec![FileRef { path: b"/a.h".to_vec(), size: 80, content: Digest([2; 32]) }]),
        counters: [
            "verify.findings",
            "verify.findings.added",
            "verify.findings.changed",
            "verify.findings.derived_changed",
            "verify.findings.derived_indeterminate",
            "verify.findings.derived_only_post",
            "verify.findings.derived_only_pre",
            "verify.findings.indeterminate",
            "verify.findings.removed",
        ]
        .into_iter()
        .map(|name| Counter {
            name: name.into(),
            value: if matches!(name, "verify.findings" | "verify.findings.changed") {
                changed
            } else {
                0
            },
        })
        .collect(),
        digests: Some(Digests { scheme: SCHEME, tu: tu_digest(&[]), groups: vec![], alt: None }),
        verdict: Some(Section {
            kind: r.kind,
            pre: if clear { PRE } else { Digest([0; 32]) },
            rules,
            reason: if clear { String::new() } else { "pre-image: no map shard".into() },
            only_pre: 0,
            only_post: 0,
            used: vec![],
            total: changed,
            findings: vec![],
        }),
        edits: None,
        binding: Some(Binding { overlay: Some(IMAGE), declared: DECLARED, pre: 0 }),
        rule_use: Some(RuleUse {
            created: vec![],
            rules,
            uses: vec![],
            kept: vec![],
            named: vec![],
            named_more: [0; 3],
        }),
        spellings: None,
        names: Some(Names::default()),
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: Some(vec![]),
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: r.pending.map(|cause| Pending {
            causes: vec![cause.into()],
            file: b"/a.h".to_vec(),
            line: 3,
            column: 1,
        }),
        pending_sites: r.sites,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        base_image: None,
    };
    shard.validate().unwrap();
    shard
}

fn report(readers: &[Reader], image: &Overlay) -> Report {
    let declared = declared();
    let mut report = Report::new(
        Header {
            plan: PLAN,
            round: 1,
            declared: DECLARED,
            rules: declared.rules_id(),
            image: vec![],
            limit: 8,
            locate: 0,
            plan_observers: readers.len().max(1) as u64,
            run: b"/store/verify.run".to_vec(),
        },
        &declared,
    );
    report.enable_migration_verdicts();
    report.overlay(IMAGE, image);
    for (i, r) in readers.iter().enumerate() {
        let s = shard(r, declared.rules_id());
        let pre = (r.kind != VerdictKind::Unverifiable)
            .then_some(MapShard::Read { status: Status::Ok, id: PRE });
        report.add_at(i as u64, &s.observer, b"/a.cpp", Some(&s), pre);
    }
    report
}

const VERIFIED: Reader = Reader { id: 1, kind: VerdictKind::Verified, sites: None, pending: None };

fn with_sites<T>(check: impl FnOnce(&Store, Digest) -> T) -> T {
    let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("wp553-report").unwrap();
    let store = Store::open(scratch.as_ref(), slip_exec::store::Access::Exclusive).unwrap();
    let id = store.publish_blob(&encode(&[group()])).unwrap();
    check(&store, id)
}

fn compare(
    image: &Overlay,
    surveyed: &[u8],
    readers: impl FnOnce(Digest) -> Vec<Reader>,
) -> Option<Comparison> {
    with_sites(|store, sites| {
        let survey = Survey { sites, applied: 1 };
        let lookup = |d: Digest| surveyed.contains(&d.0[0]).then_some(survey);
        classify(store, lookup, &report(&readers(sites), image), image).unwrap()
    })
}

fn charged(out: &Comparison) {
    assert!(out.carried.is_empty() && out.restored.is_empty());
    let [issue] = out.issues.as_slice() else { panic!("{:?}", out.issues) };
    assert_eq!(issue.cause, "ownership_pending");
    assert_eq!(issue.source, Source::Pending { file: 0, lo: 8, hi: 10 });
}

#[test]
fn wp553_classify_charges_a_reader_whose_groups_all_vanished() {
    // Both compared states can witness disappearance even without 44 or 52.
    for kind in [VerdictKind::Verified, VerdictKind::Mismatch] {
        let out = compare(&image(8, 10, 2), &[1], |_| vec![Reader { kind, ..VERIFIED }]);
        charged(&out.unwrap());
    }
}

#[test]
fn wp553_classify_refuses_an_applied_group_the_survey_never_had() {
    // Section 52 alone still names an input to the image.
    let out = compare(&image(8, 10, 2), &[], |id| vec![Reader { sites: Some(id), ..VERIFIED }]);
    charged(&out.unwrap());
}

#[test]
fn wp553_classify_without_sites_cannot_clear_a_finding() {
    for surveyed in [&[][..], &[1]] {
        let out = compare(&image(16, 16, 0), surveyed, |_| {
            vec![Reader { pending: Some("skipped"), ..VERIFIED }]
        });
        assert!(out.is_none());
    }
}

#[test]
fn wp553_classify_with_inconsistent_causes_cannot_clear_a_finding() {
    let out = compare(&image(16, 16, 0), &[1], |id| {
        vec![Reader { sites: Some(id), pending: Some("other"), ..VERIFIED }]
    });
    assert!(out.is_none());
}

#[test]
fn wp553_section_52_must_hold_exactly_the_causes_of_section_44() {
    with_sites(|store, _| {
        let overlay = image(16, 16, 0);
        let one = &["skipped"][..];
        let both = &["other", "skipped"][..];
        for (held, reported) in [(one, both), (both, one)] {
            let group = Group { causes: held.iter().map(ToString::to_string).collect(), ..group() };
            let sites = store.publish_blob(&encode(&[group])).unwrap();
            let survey = Survey { sites, applied: 1 };
            let reader = Reader { sites: Some(sites), pending: Some("skipped"), ..VERIFIED };
            let mut row = shard(&reader, declared().rules_id());
            row.ownership_pending.as_mut().unwrap().causes =
                reported.iter().map(ToString::to_string).collect();
            row.validate().unwrap();
            let mut report = report(&[], &overlay);
            let pre = Some(MapShard::Read { status: Status::Ok, id: PRE });
            report.add_at(0, &row.observer, b"/a.cpp", Some(&row), pre);
            let out = classify(store, |_| Some(survey), &report, &overlay).unwrap();
            assert!(out.is_none(), "52 {held:?}, 44 {reported:?}");
        }
    });
}

#[test]
fn wp553_classify_leaves_an_uncompared_readers_finding_open() {
    let out = compare(&image(16, 16, 0), &[1, 2], |id| {
        let sites = Some(id);
        let pending = Some("skipped");
        vec![
            Reader { sites, pending, ..VERIFIED },
            Reader { id: 2, kind: VerdictKind::Unverifiable, sites, pending },
        ]
    });
    assert!(out.is_none());
}

fn gate(store: &Store, image: &Overlay, survey: Survey, readers: &[Reader]) -> Verdict {
    let mut report = report(readers, image);
    report.set_ownership(OwnershipFoldResult {
        folded_observers: readers.iter().filter(|r| r.kind != VerdictKind::Unverifiable).count()
            as u64,
        ..Default::default()
    });
    let lookup = |d: Digest| (d == Digest([1; 32])).then_some(survey);
    let input = JudgeInput { plan: PLAN, declared: DECLARED, round: 1, overlay: IMAGE, sites: &[] };
    judge(store, lookup, &report, image, input, BTreeSet::new()).unwrap().1
}

#[test]
fn wp553_judge_lists_no_carry_while_a_reader_is_missing() {
    with_sites(|store, id| {
        for lost in [false, true] {
            let kind = if lost { VerdictKind::Unverifiable } else { VerdictKind::Verified };
            let readers = [
                Reader { sites: Some(id), pending: Some("skipped"), ..VERIFIED },
                Reader { id: 2, kind, ..VERIFIED },
            ];
            let verdict =
                gate(store, &image(16, 16, 0), Survey { sites: id, applied: 1 }, &readers);
            assert_eq!(verdict.missing.is_empty(), !lost);
            assert_eq!(verdict.carried.len(), usize::from(!lost));
            assert_eq!(verdict.accepts(), !lost);
        }
    });
}

#[test]
fn wp553_judge_keeps_an_unmatched_finding_and_charges_a_vanished_group() {
    with_sites(|store, id| {
        for pending in [Some("skipped"), None] {
            let verdict = gate(
                store,
                &image(8, 10, 2),
                Survey { sites: id, applied: 1 },
                &[Reader { pending, ..VERIFIED }],
            );
            assert!(verdict.checked && !verdict.accepts());
            let [issue] = verdict.issues.as_slice() else { panic!("{:?}", verdict.issues) };
            assert_eq!(issue.cause, "ownership_pending");
            if pending.is_some() {
                // A finding without its companion sites keeps the report's own issue.
                assert_eq!(issue.source, Source::Missing);
            } else {
                // No finding remains, so only the comparison can supply this issue.
                assert_eq!(issue.source, Source::Pending { file: 0, lo: 8, hi: 10 });
            }
        }
    });
}

#[test]
fn wp553_classify_reads_no_disappearance_from_a_failed_parse() {
    let image = image(8, 10, 2);
    let mut lost = shard(&VERIFIED, declared().rules_id());
    lost.outcome.status = Status::Diagnosed;
    lost.counters = vec![Counter { name: "pp.tokens".into(), value: 3 }];
    lost.digests = None;
    lost.verdict = None;
    lost.rule_use = None;
    lost.names = None;
    lost.ownership = None;
    lost.validate().unwrap();
    let mut report = report(&[], &image);
    let pre = Some(MapShard::Read { status: Status::Ok, id: PRE });
    report.add_at(0, &lost.observer, b"/a.cpp", Some(&lost), pre);
    with_sites(|store, sites| {
        let lookup = |_| Some(Survey { sites, applied: 1 });
        let out = classify(store, lookup, &report, &image).unwrap().unwrap();
        assert!(out.issues.is_empty() && out.carried.is_empty());
        assert!(out.restored.is_empty());
    });
}

#[test]
fn wp553_judge_restores_only_a_previously_applied_matching_group() {
    with_sites(|store, id| {
        let reader = Reader { sites: Some(id), pending: Some("skipped"), ..VERIFIED };
        for applied in [0, 1] {
            let verdict = gate(
                store,
                &image(16, 16, 0),
                Survey { sites: id, applied },
                std::slice::from_ref(&reader),
            );
            assert!(verdict.accepts());
            assert_eq!(verdict.carried.len(), 1);
            let expected =
                if applied == 0 { BTreeSet::from([Digest([1; 32])]) } else { BTreeSet::new() };
            assert_eq!(verdict.unverified, expected);
        }
    });
}

#[test]
fn wp553_adoption_checks_the_reader_sites_and_applied_count() {
    use crate::migrate_run::blame;

    with_sites(|store, sites| {
        let mut row = shard(&Reader { sites: Some(sites), ..VERIFIED }, declared().rules_id());
        row.counters.push(Counter { name: APPLIED.into(), value: 1 });
        let mut survey = blame::Survey::default();
        assert_eq!(survey.pending(row.observer), None);
        let mut adopt = |row: &Shard, expected| {
            survey.observe(store, row).unwrap();
            assert_eq!(survey.pending(row.observer), expected);
        };
        adopt(&row, Some(Survey { sites, applied: 1 }));

        // The lookup answers with the row adopted last, field by field.
        row.counters.pop();
        adopt(&row, Some(Survey { sites, applied: 0 }));
        row.counters.push(Counter { name: APPLIED.into(), value: 1 });
        let other = Digest([51; 32]);
        row.pending_sites = Some(other);
        adopt(&row, Some(Survey { sites: other, applied: 1 }));

        // A second reader without groups has no record of its own and
        // leaves the first reader's record alone.
        let first = std::mem::replace(&mut row.observer, Digest([52; 32]));
        row.pending_sites = None;
        adopt(&row, None);
        assert_eq!(survey.pending(first), Some(Survey { sites: other, applied: 1 }));
    });
}

/// The survey starts with the original walk. A later pass adopts a new
/// observation of the same reader. When that one has no groups, the
/// earlier record must go.
#[test]
fn zz_adopting_a_row_without_groups_drops_the_readers_earlier_record() {
    use crate::migrate_run::blame;

    with_sites(|store, sites| {
        let mut row = shard(&Reader { sites: Some(sites), ..VERIFIED }, declared().rules_id());
        let mut survey = blame::Survey::default();
        survey.observe(store, &row).unwrap();
        assert_eq!(survey.pending(row.observer), Some(Survey { sites, applied: 0 }));
        row.pending_sites = None;
        survey.observe(store, &row).unwrap();
        assert_eq!(survey.pending(row.observer), None);
    });
}

#[test]
fn wp553_pass_one_gives_the_same_verdict_from_both_survey_lookups() {
    use crate::migrate_run::blame;

    with_sites(|store, sites| {
        let reader = Reader { sites: Some(sites), pending: Some("skipped"), ..VERIFIED };
        let mut row = shard(&reader, declared().rules_id());
        row.counters.push(Counter { name: APPLIED.into(), value: 1 });
        let mut adopted = blame::Survey::default();
        adopted.observe(store, &row).unwrap();
        let original = [UnitTrack {
            pending_sites: Survey::from_shard(&row),
            observer: row.observer,
            main_path: b"/a.cpp".to_vec(),
            round0_status: Status::Ok,
            inputs: BTreeSet::new(),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            udir_witness: BTreeMap::new(),
            rounds: vec![],
        }];
        for image in [image(16, 16, 0), image(8, 10, 2)] {
            let mut report = report(std::slice::from_ref(&reader), &image);
            report.set_ownership(OwnershipFoldResult { folded_observers: 1, ..Default::default() });
            let check = |lookup: &dyn Fn(Digest) -> Option<Survey>| {
                let input = JudgeInput {
                    plan: PLAN,
                    declared: DECLARED,
                    round: 1,
                    overlay: IMAGE,
                    sites: &[],
                };
                judge(store, lookup, &report, &image, input, BTreeSet::new()).unwrap()
            };
            let (ordinary, from_tracks) = check(&survey(&original));
            let (ladder, from_adoption) = check(&|id| adopted.pending(id));
            assert_eq!(ordinary, ladder);
            assert_eq!(format!("{from_tracks:?}"), format!("{from_adoption:?}"));
            assert_eq!(from_tracks.accepts(), image.files[0].spans[0].pre_lo == 16);
        }
    });
}
