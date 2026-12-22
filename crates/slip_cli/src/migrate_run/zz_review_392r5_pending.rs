//! Review probe (round 5): clauses of `pending.rs` that no landed test
//! reaches. `classify` is read here on a real `Report`; the others go
//! through `Comparison::observe`.
use super::*;
use slip_model::declared::Declared;
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::keys::{KeyKind, Name, Parent, Rule};
use slip_model::names::Names;
use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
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

fn span(pre: (u64, u64), post: (u64, u64)) -> OverlaySpan {
    OverlaySpan { pre_lo: pre.0, pre_hi: pre.1, post_lo: post.0, post_hi: post.1 }
}

fn file(path: &[u8], spans: Vec<OverlaySpan>) -> OverlayFile {
    OverlayFile {
        path: path.to_vec(),
        pre: Content { size: 80, content: Digest([1; 32]) },
        post: Content { size: 80, content: Digest([2; 32]) },
        spans,
    }
}

fn overlay(files: Vec<OverlayFile>) -> Overlay {
    Overlay {
        edits: Digest([3; 32]),
        files,
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    }
}

/// Definition [0, 12), opener [20, 32) of `/a.h`.
fn group() -> Group {
    Group {
        directive: (b"/a.h".to_vec(), 20, 32),
        line: 3,
        column: 1,
        causes: vec!["skipped".into()],
        definitions: vec![(b"/a.h".to_vec(), 0, 12)],
        unknown: false,
    }
}

/// A same-length replacement inside the definition of [`group`].
fn edited() -> Overlay {
    overlay(vec![file(b"/a.h", vec![span((8, 10), (8, 10))])])
}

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
        .map(|name| Counter { name: name.into(), value: 0 })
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
            total: 0,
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

/// Run `classify` where every surveyed reader had exactly `before`.
fn judged(
    readers: &[Reader],
    surveyed: &[u8],
    image: &Overlay,
    before: &[Group],
    sites: impl Fn(&Store, &[Group]) -> Option<Digest>,
) -> Option<Comparison> {
    let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("zz-392r5").unwrap();
    let store = Store::open(scratch.as_ref(), slip_exec::store::Access::Exclusive).unwrap();
    let id = store.publish_blob(&encode(before)).unwrap();
    let readers: Vec<_> = readers
        .iter()
        .map(|r| Reader {
            sites: r.sites.and_then(|_| sites(&store, before)),
            kind: r.kind,
            id: r.id,
            pending: r.pending,
        })
        .collect();
    let survey = Survey { sites: id, applied: before.len() as u64 };
    let lookup = |d: Digest| surveyed.contains(&d.0[0]).then_some(survey);
    classify(&store, lookup, &report(&readers, image), image).unwrap()
}

fn all(store: &Store, groups: &[Group]) -> Option<Digest> {
    Some(store.publish_blob(&encode(groups)).unwrap())
}

const SITES: Option<Digest> = Some(Digest([0; 32]));

/// WP-553: "Where a verified reader no longer has a skipped group, an edit
/// inside its original directive or definition still refutes that edit."
/// The reader has neither section 52 nor section 44 on this image.
#[test]
fn zz_classify_charges_a_reader_whose_groups_all_vanished() {
    let r = [Reader { id: 1, kind: VerdictKind::Verified, sites: None, pending: None }];
    let out = judged(&r, &[1], &edited(), &[group()], all).unwrap();
    assert!(out.carried.is_empty() && out.restored.is_empty());
    let [issue] = out.issues.as_slice() else { panic!("{:?}", out.issues) };
    assert_eq!(issue.source, Source::Pending { file: 0, lo: 8, hi: 10 });
}

/// A group that appears with the image, applied by the walk (section 52
/// without section 44), for a reader whose survey had none.
#[test]
fn zz_classify_refuses_an_applied_group_the_survey_never_had() {
    let r = [Reader { id: 1, kind: VerdictKind::Verified, sites: SITES, pending: None }];
    let out = judged(&r, &[], &edited(), &[group()], all).unwrap();
    assert!(out.carried.is_empty() && out.restored.is_empty());
    let [issue] = out.issues.as_slice() else { panic!("{:?}", out.issues) };
    assert_eq!(issue.source, Source::Pending { file: 0, lo: 8, hi: 10 });
}

/// "An older post shard with 44 alone cannot certify a complete set": no
/// comparison, so the report's own section 44 issue stays open.
#[test]
fn zz_classify_without_section_52_cannot_answer_a_section_44_finding() {
    let r = [Reader { id: 1, kind: VerdictKind::Verified, sites: None, pending: Some("skipped") }];
    let still = overlay(vec![file(b"/a.h", vec![])]);
    assert!(judged(&r, &[], &still, &[group()], all).is_none(), "no survey");
    assert!(judged(&r, &[1], &still, &[group()], all).is_none(), "surveyed");
}

/// Section 52 must hold every cause section 44 reports.
#[test]
fn zz_classify_with_inconsistent_causes_cannot_answer_the_finding() {
    let r = [Reader { id: 1, kind: VerdictKind::Verified, sites: SITES, pending: Some("other") }];
    let still = overlay(vec![file(b"/a.h", vec![])]);
    assert!(judged(&r, &[1], &still, &[group()], all).is_none());
}

/// A finding of a reader verify could not compare is left over.
#[test]
fn zz_classify_leaves_an_uncompared_readers_finding_open() {
    let r = [
        Reader { id: 1, kind: VerdictKind::Verified, sites: SITES, pending: Some("skipped") },
        Reader { id: 2, kind: VerdictKind::Unverifiable, sites: SITES, pending: Some("skipped") },
    ];
    let still = overlay(vec![file(b"/a.h", vec![])]);
    assert!(judged(&r, &[1, 2], &still, &[group()], all).is_none());
}

/// Two readers on one image: the first one's open issue does not keep the
/// second one's tier from being restored, in plan order.
#[test]
fn zz_an_earlier_readers_issue_does_not_demote_the_next_reader() {
    let image = edited();
    let other = Group { definitions: vec![(b"/b.h".to_vec(), 0, 12)], ..group() };
    let mut out = Comparison::default();
    out.observe(Digest([1; 32]), &image, &[group()], 1, &[group()], true);
    out.observe(Digest([2; 32]), &image, std::slice::from_ref(&other), 1, &[other.clone()], true);
    assert_eq!((out.issues.len(), out.carried.len()), (1, 1));
    assert_eq!(out.restored, BTreeSet::from([Digest([2; 32])]));
}

/// The charge names the overlay file of the edit, not the first file.
#[test]
fn zz_the_charge_names_the_edited_file() {
    let image = overlay(vec![
        file(b"/0.h", vec![span((8, 10), (8, 10))]),
        file(b"/a.h", vec![span((8, 10), (8, 10))]),
    ]);
    for post in [vec![], vec![group()]] {
        let mut out = Comparison::default();
        out.observe(Digest([1; 32]), &image, &[group()], 1, &post, false);
        let [issue] = out.issues.as_slice() else { panic!("{:?}", out.issues) };
        assert_eq!(issue.source, Source::Pending { file: 1, lo: 8, hi: 10 });
    }
}

/// One edit across two inputs of a group is still one unique charge.
#[test]
fn zz_one_edit_across_two_inputs_is_a_unique_charge() {
    let row =
        Group { definitions: vec![(b"/a.h".to_vec(), 0, 9), (b"/a.h".to_vec(), 9, 18)], ..group() };
    for post in [vec![], vec![row.clone()]] {
        let mut out = Comparison::default();
        out.observe(Digest([1; 32]), &edited(), std::slice::from_ref(&row), 1, &post, false);
        let [issue] = out.issues.as_slice() else { panic!("{:?}", out.issues) };
        assert_eq!(issue.source, Source::Pending { file: 0, lo: 8, hi: 10 });
    }
}

/// While a reader has no verdict the gate lists nothing as carried.
#[test]
fn zz_judge_lists_no_carry_while_a_reader_is_missing() {
    let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("zz-392r5").unwrap();
    let store = Store::open(scratch.as_ref(), slip_exec::store::Access::Exclusive).unwrap();
    let id = store.publish_blob(&encode(&[group()])).unwrap();
    let still = overlay(vec![file(b"/a.h", vec![])]);
    for lost in [false, true] {
        let kind = if lost { VerdictKind::Unverifiable } else { VerdictKind::Verified };
        let readers = [
            Reader {
                id: 1,
                kind: VerdictKind::Verified,
                sites: Some(id),
                pending: Some("skipped"),
            },
            Reader { id: 2, kind, sites: None, pending: None },
        ];
        let mut report = report(&readers, &still);
        report.set_ownership(OwnershipFoldResult {
            folded_observers: if lost { 1 } else { 2 },
            ..Default::default()
        });
        let lookup = |d: Digest| (d == Digest([1; 32])).then_some(Survey { sites: id, applied: 1 });
        let input =
            JudgeInput { plan: PLAN, declared: DECLARED, round: 1, overlay: IMAGE, sites: &[] };
        let (_, verdict) = judge(&store, lookup, &report, &still, input, BTreeSet::new()).unwrap();
        assert_eq!(verdict.missing.is_empty(), !lost);
        assert_eq!(verdict.carried.len(), usize::from(!lost));
        assert_eq!(verdict.accepts(), !lost);
    }
}

/// WP-553: "A failed parse cannot establish disappearance." The reader's
/// survey group is touched, but its post-image did not parse.
#[test]
fn zz_classify_reads_no_disappearance_from_a_failed_parse() {
    let image = edited();
    let r = Reader { id: 1, kind: VerdictKind::Verified, sites: None, pending: None };
    let declared = declared();
    let mut lost = shard(&r, declared.rules_id());
    lost.outcome.status = Status::Diagnosed;
    lost.counters = vec![Counter { name: "pp.tokens".into(), value: 3 }];
    lost.digests = None;
    lost.verdict = None;
    lost.rule_use = None;
    lost.names = None;
    lost.ownership = None;
    lost.validate().unwrap();
    let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("zz-392r5").unwrap();
    let store = Store::open(scratch.as_ref(), slip_exec::store::Access::Exclusive).unwrap();
    let id = store.publish_blob(&encode(&[group()])).unwrap();
    let mut report = report(&[], &image);
    let pre = Some(MapShard::Read { status: Status::Ok, id: PRE });
    report.add_at(0, &lost.observer, b"/a.cpp", Some(&lost), pre);
    let lookup = |_| Some(Survey { sites: id, applied: 1 });
    let out = classify(&store, lookup, &report, &image).unwrap().unwrap();
    assert!(out.issues.is_empty() && out.carried.is_empty(), "{:?}", out.issues);
}
