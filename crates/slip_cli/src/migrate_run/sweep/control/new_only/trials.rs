//! Exercise proposal, installation and withdrawal on the same projected pair.
use super::*;
use slip_model::edits::TokenRange;

const KEY: Digest = Digest([21; 32]);
const READER: Digest = Digest([22; 32]);
const OTHER: Digest = Digest([23; 32]);
const HEADER: &[u8] = b"/s/shared.h";

#[derive(Clone, Copy)]
enum Companion {
    Separate,
    Tied,
}

#[derive(Default)]
struct Case {
    names: Vec<Vec<Vec<u8>>>,
    owners: Vec<(u64, u64, Digest, bool)>,
    subjects: Vec<Digest>,
    extra_rung: bool,
    companion: Option<Companion>,
    opening: Option<&'static str>,
}

fn pair() -> Case {
    Case {
        names: vec![vec![b"legacy".to_vec()]],
        owners: vec![(16, 22, KEY, false)],
        subjects: vec![KEY],
        ..Case::default()
    }
}

fn literal(s: &[u8]) -> Rung {
    Rung::replace(vec![Piece::Literal(s.to_vec())])
}

fn projection(at: &Site, case: Case) -> Projection {
    let Site::Range(range) = at else { unreachable!() };
    let mut offers = Proposals::default();
    let mut rungs = vec![(1, literal(b"::legacy; using namespace ::acme"))];
    if case.extra_rung {
        rungs.push((2, literal(b"::other")));
    }
    offers.add(Proposal { site: at.clone(), rungs, subjects: case.subjects, unit: vec![] });
    if let Some(companion) = case.companion {
        let slot =
            Site::Insert(Insertion { path: HEADER.to_vec(), at: 23, side: Side::After, rank: 2 });
        let insertion = Rung::Write {
            pieces: vec![Piece::Literal(b"using namespace ::acme;".to_vec())],
            token: Some(TokenRange { lo: 22, hi: 23 }),
        };
        offers.add(Proposal {
            site: slot.clone(),
            rungs: vec![(1, insertion)],
            subjects: vec![KEY],
            unit: vec![],
        });
        if matches!(companion, Companion::Tied) {
            let other = site(HEADER, 40, 46);
            offers.add(Proposal {
                site: other.clone(),
                rungs: vec![(1, literal(b"acme"))],
                subjects: vec![KEY],
                unit: vec![],
            });
            offers.tie([&slot, &other]);
        }
    }
    let mut p = Projection {
        ladders: offers.reduce(|_, _| Base { rank: 0, start: true }),
        ..Projection::default()
    };
    assert!(p.ladders.advance(at));
    if matches!(case.companion, Some(Companion::Separate)) {
        let slot = p.ladders.sites.keys().find(|s| matches!(s, Site::Insert(_))).unwrap().clone();
        assert!(p.ladders.advance(&slot));
    }
    p.ladders.nominations.insert(range.clone(), READER);
    let origin = (HEADER.to_vec(), 0);
    p.survey.directives.insert(origin.clone(), case.names.into_iter().collect());
    p.survey.directive_uses.entry(origin).or_default();
    p
}

fn exercise(mut case: Case, test: impl FnOnce(&mut Engine<'_, '_>, &Site)) {
    let at = site(HEADER, 16, 22);
    let mut table = Physical::default();
    table
        .directives
        .entry(HEADER.to_vec())
        .or_default()
        .insert((0, 23), std::mem::take(&mut case.owners).into_iter().collect());
    if let Some(skip) = case.opening {
        let nominee = slip_reduce::fold::Nominee {
            token_end: 5,
            skip: skip.into(),
            inline: vec![false],
            members: Some(BTreeSet::from([KEY])),
            file_anchor: Some((0, 5)),
            ..Default::default()
        };
        table
            .nominees
            .entry(HEADER.to_vec())
            .or_default()
            .insert((0, 23), BTreeMap::from([(READER, BTreeSet::from([nominee]))]));
    }
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let mut p = projection(&at, case);
    restore::tests::fixture(|input, _, _| {
        let mut engine = Engine {
            initial: Rc::new(p.ladders.sites.clone()),
            input_sets: BTreeMap::new(),
            p: &mut p,
            basis: input.basis,
            offers: &mut Offers::default(),
            context: Context { table: &table, rule: &rule },
            declare: &|_, _| unreachable!(),
            driver: &mut Driver::default(),
            err: &mut Vec::new(),
            movers: BTreeSet::from([KEY]),
            counts: Counts::default(),
            judges: 0,
            discovered: BTreeMap::new(),
            changes: BTreeMap::new(),
            directive_forms: Forms::default(),
        };
        test(&mut engine, &at);
    });
}

// Feed each bit through the stored directive record. No keyed use can
// account for the block, and neither source can mask a missing sibling.
fn unkeyed_only(reached: bool, witnessed: bool) {
    use slip_model::migrate::{
        DirectiveEntry, DirectiveScope, DirectiveWitnessRecord, DirectivesFact, FactBlob, Facts,
    };
    exercise(pair(), |e, at| {
        let row = DirectivesFact {
            entries: vec![DirectiveEntry {
                file_offset: 0,
                unit_pos: 0,
                scope: DirectiveScope::Namespace(vec![]),
                nominated: e.context.rule.from.clone(),
                reached: vec![],
                reached_unkeyed: reached,
                witnesses: DirectiveWitnessRecord::Exact {
                    keys: vec![],
                    namespaces: vec![],
                    unkeyed: witnessed,
                },
                before_sample: vec![],
                has_more_before: false,
                before_unkeyed: false,
                before_nested_sample: vec![],
                has_more_before_nested: false,
                before_nested_unkeyed: false,
                after_sample: vec![],
                has_more_after: false,
                after_unkeyed: false,
            }],
        }
        .into_row();
        let blob = FactBlob::new(HEADER.to_vec(), vec![row]);
        let id = StoreBlobs(e.basis.store).put(&blob.to_bytes()).unwrap();
        let mut shard = Shard::from_json(
            &slip_model::json::parse(include_bytes!(
                "../../../../../../slip_model/tests/golden/shard.json"
            ))
            .unwrap(),
        )
        .unwrap();
        shard.facts =
            Some(Facts { rule: e.context.rule.clone(), pp_complete: true, blobs: vec![id] });
        e.p.survey = blame::Survey::default();
        e.p.survey.observe(e.basis.store, &shard).unwrap();
        assert!(matches!(e.directive_form(at), Some(Form::Blocked("old_directive_view_in_use"))));
    });
}

#[test]
fn wp558_an_unkeyed_reach_alone_preserves_the_old_view() {
    unkeyed_only(true, false);
}

#[test]
fn wp558_an_unkeyed_exact_witness_alone_preserves_the_old_view() {
    unkeyed_only(false, true);
}

fn inapplicable(case: Case) {
    exercise(case, |e, at| assert!(e.directive_form(at).is_none()));
}

#[test]
fn wp558_different_nominated_paths_exclude_the_trial() {
    let mut case = pair();
    case.names.push(vec![b"other".to_vec()]);
    inapplicable(case);
}

#[test]
fn wp558_two_owners_at_the_same_range_exclude_the_trial() {
    let mut case = pair();
    case.owners.push((16, 22, OTHER, false));
    inapplicable(case);
}

#[test]
fn wp558_a_wider_owner_range_excludes_the_trial() {
    inapplicable(Case { owners: vec![(14, 22, KEY, false)], ..pair() });
}

#[test]
fn wp558_a_third_rung_excludes_the_trial() {
    inapplicable(Case { extra_rung: true, ..pair() });
}

#[test]
fn wp558_a_second_subject_excludes_the_trial() {
    inapplicable(Case { subjects: vec![KEY, OTHER], ..pair() });
}

#[test]
fn wp558_a_tied_duplicate_cannot_retire_alone() {
    exercise(Case { companion: Some(Companion::Separate), ..pair() }, |e, at| {
        assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, Some(_)))));
    });
    exercise(Case { companion: Some(Companion::Tied), ..pair() }, |e, at| {
        assert!(matches!(
            e.directive_form(at),
            Some(Form::Blocked("incompatible_directive_insertion"))
        ));
    });
}

// The proposal and replay paths read the captured ladder, verdict and
// requesters. Supply valid inert records for the rest of the image.
fn control(e: &Engine<'_, '_>, at: &Site, rejected: bool) -> Control {
    let overlay = Overlay::from_json(
        &slip_model::json::parse(include_bytes!(
            "../../../../../../slip_model/tests/golden/overlay.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let id = protocol::ImageId {
        plan: e.basis.plan_id.0,
        overlay: e.p.ladders.sites[at].chosen().content_id().0,
        declared: KEY.0,
    };
    let image = Prepared {
        id,
        files: BTreeMap::new(),
        overlay: Arc::new(overlay),
        lines: LineCounts::default(),
        set_id: OTHER,
        set: e.basis.ordinary.clone(),
        sites: vec![],
        choices: vec![],
        ordinary_sites: BTreeSet::new(),
        frame: Frame::capture(e.p),
        applied: BTreeSet::new(),
        unchanged: false,
    };
    let mut verdict = publication::Verdict::default();
    let mut failures = BTreeMap::new();
    let mut requests = BTreeMap::new();
    if rejected {
        verdict.rejected.entry(READER).or_default();
        failures.insert(at.clone(), "diagnostic");
        requests.insert(at.clone(), BTreeMap::from([(READER.0, BTreeSet::from([OTHER.0]))]));
    }
    let evidence = Measured {
        frame: Frame::capture(e.p),
        failures,
        refutations: vec![],
        verdict,
        refuted: withdraw::Refuted::default(),
        evidence: crate::verify_diagnostics::Evidence::default(),
        ready: !rejected,
        requests,
        missing_roots: BTreeSet::from([at.clone()]),
        declared_id: KEY,
    };
    let reader = protocol::Reader { accepted: !rejected, ..Default::default() };
    let judgment = protocol::Judgment { evidence, readers: BTreeMap::from([(READER.0, reader)]) };
    Control { image, id, judgment: Rc::new(judgment), accepted: BTreeSet::new() }
}

fn propose(e: &mut Engine<'_, '_>, at: &Site) -> (Control, Unit) {
    let c = control(e, at, true);
    let mut units = e.next_units(&c, &protocol::Ledger::default());
    assert_eq!(units.len(), 1);
    let unit = units.pop().unwrap();
    assert_eq!(unit.deltas.len(), 1);
    assert!(e.directive_forms.tried.contains_key(unit.deltas.first().unwrap()));
    (c, unit)
}

#[test]
fn wp558_a_stale_pair_cannot_install_the_new_only_write() {
    exercise(pair(), |e, at| {
        let (c, unit) = propose(e, at);
        e.p.ladders.undo(at);
        let before = e.p.ladders.sites[at].clone();
        assert!(!e.apply_units(&c, &[unit]));
        assert_eq!(e.p.ladders.sites[at], before);
    });
}

#[test]
fn wp558_withdrawing_the_new_only_step_restores_the_complete_pair() {
    exercise(pair(), |e, at| {
        let (c, unit) = propose(e, at);
        let before = e.p.ladders.sites[at].clone();
        assert!(e.apply_units(&c, std::slice::from_ref(&unit)));
        assert_eq!(e.p.ladders.sites[at].chosen(), &literal(b"::acme"));
        // The step entered the control, but its requester still rejects.
        let mut rejected = control(e, at, true);
        let target = Box::new(unit.deltas.first().unwrap().clone());
        rejected.accepted.insert(unit.deltas);
        assert!(e.apply_units(&rejected, &[Unit::one(Delta::Withdraw { target })]));
        assert_eq!(e.p.ladders.sites[at], before);
    });
}

#[test]
fn wp558_a_later_passing_judgment_clears_the_recorded_refusal() {
    exercise(pair(), |e, at| {
        let (c, unit) = propose(e, at);
        assert!(e.apply_units(&c, &[unit]));
        let rejected = control(e, at, true);
        e.directive_forms.observe(&rejected);
        assert!(e.directive_forms.rejected(&protocol::Ledger::default()).contains(at));
        let accepted = control(e, at, false);
        e.directive_forms.observe(&accepted);
        let mut report = json_obj(vec![]);
        std::mem::take(&mut e.directive_forms).report(&mut report, &protocol::Ledger::default());
        assert!(report.get("directive_skips").is_none());
    });
}

fn opening() -> Case {
    Case { opening: Some("enclosing_scope"), ..pair() }
}

fn is_opening(delta: &Delta) -> bool {
    matches!(delta, Delta::Insert { kind: "namespace_anchor", .. })
}

// A prior rejection survives the return to the control. The current
// diagnostic still asks for a repair but is not a fresh lookup miss.
fn after_refusal(e: &mut Engine<'_, '_>, at: &Site) -> Control {
    e.directive_forms.failed.insert(at.clone());
    let mut c = control(e, at, true);
    Rc::get_mut(&mut c.judgment).unwrap().evidence.missing_roots.clear();
    c
}

#[test]
fn wp560_a_refuted_opening_cannot_claim_the_site_again() {
    exercise(opening(), |e, at| {
        let c = after_refusal(e, at);
        let mut ledger = protocol::Ledger::default();
        let units = e.next_units(&c, &ledger);
        assert_eq!(units.len(), 1);
        let opening = units[0].deltas.iter().find(|d| is_opening(d)).unwrap().clone();
        assert!(e.directive_forms.anchored.remove(at).is_some());
        ledger.refute_for_test(opening.clone(), &c);
        assert!(!ledger.available(&opening));
        let retry = e.next_units(&c, &ledger);
        assert!(retry.iter().all(|u| !u.deltas.contains(&opening)));
        assert!(!e.directive_forms.anchored.contains_key(at));
    });
}

#[test]
fn wp560_an_anchor_cannot_split_a_tied_second_directive() {
    for companion in [Companion::Separate, Companion::Tied] {
        exercise(Case { companion: Some(companion), ..opening() }, |e, at| {
            let c = after_refusal(e, at);
            let units = e.next_units(&c, &protocol::Ledger::default());
            let offered = units.iter().any(|u| u.deltas.iter().any(is_opening));
            assert_eq!(offered, matches!(companion, Companion::Separate));
            assert_eq!(e.directive_forms.anchored.contains_key(at), offered);
        });
    }
}

#[test]
fn wp560_an_untried_rung_precedes_a_recorded_opening() {
    exercise(Case { extra_rung: true, ..opening() }, |e, at| {
        let c = after_refusal(e, at);
        let units = e.next_units(&c, &protocol::Ledger::default());
        assert_eq!(units.len(), 1);
        let expected = literal(b"::other").content_id().0;
        assert!(
            matches!(units[0].deltas.first(), Some(Delta::Step { write, .. }) if *write == expected)
        );
        assert!(!e.directive_forms.anchored.contains_key(at));
    });
}

#[test]
fn wp560_file_scope_relaxes_enclosing_scope_but_never_a_namespace_alias() {
    // Hold the lexical token, inline path and opening membership fixed.
    // The alias is a recorded nomination, not a namespace to reopen.
    exercise(opening(), |e, at| assert!(e.p.file_anchor(at, e.context).is_ok()));
    exercise(Case { opening: Some("namespace_alias"), ..pair() }, |e, at| {
        assert_eq!(e.p.file_anchor(at, e.context).err(), Some("namespace_alias"));
    });
}

// Review probe: one reader has a file anchor, the other has none (the
// header is included inside a linkage specification). The rows are read in
// digest order, so check the readers both ways round.
#[test]
fn zz560_r2_readers_must_agree_on_the_file_anchor_in_either_order() {
    let nominee = |file_anchor| slip_reduce::fold::Nominee {
        token_end: 5,
        skip: "enclosing_scope".into(),
        inline: vec![false],
        members: Some(BTreeSet::from([KEY])),
        file_anchor,
        ..Default::default()
    };
    for (first, second) in [(Some((0, 5)), None), (None, Some((0, 5)))] {
        exercise(pair(), |e, at| {
            let mut table = Physical::default();
            table.directives.clone_from(&e.context.table.directives);
            table.nominees.entry(HEADER.to_vec()).or_default().insert(
                (0, 23),
                BTreeMap::from([
                    (READER, BTreeSet::from([nominee(first)])),
                    (OTHER, BTreeSet::from([nominee(second)])),
                ]),
            );
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            let cx = Context { table: &table, rule: &rule };
            assert_eq!(e.p.file_anchor(at, cx).err(), Some("different_openings"));
        });
    }
}

// Review probe: an unrelated write already applied after the semicolon is not
// the second directive. The opening must not be offered around it.
#[test]
fn zz560_r2_an_opening_is_not_offered_around_a_different_write() {
    exercise(opening(), |e, at| {
        let slot =
            Site::Insert(Insertion { path: HEADER.to_vec(), at: 23, side: Side::After, rank: 2 });
        let mut offers = Proposals::default();
        offers.add(Proposal {
            site: slot.clone(),
            rungs: vec![(
                1,
                Rung::Write {
                    pieces: vec![Piece::Literal(b"using namespace ::other;".to_vec())],
                    token: Some(TokenRange { lo: 22, hi: 23 }),
                },
            )],
            subjects: vec![KEY],
            unit: vec![],
        });
        e.p.ladders.sites.extend(offers.reduce(|_, _| Base { rank: 0, start: true }).sites);
        assert!(e.p.ladders.advance(&slot));
        let c = after_refusal(e, at);
        let units = e.next_units(&c, &protocol::Ledger::default());
        assert!(units.iter().all(|u| !u.deltas.iter().any(is_opening)));
        assert!(!e.directive_forms.anchored.contains_key(at));
    });
}

// Review probe: a proposed opening that is not in the judged control does not
// serve its site. The site keeps its row in the report.
#[test]
fn zz560_r2_an_opening_outside_the_control_does_not_hide_the_skip() {
    exercise(opening(), |e, at| {
        let c = after_refusal(e, at);
        let units = e.next_units(&c, &protocol::Ledger::default());
        assert!(units.iter().any(|u| u.deltas.iter().any(is_opening)));
        assert!(e.directive_forms.anchored.contains_key(at));
        e.directive_forms.observe(&c);
        let mut report = json_obj(vec![]);
        std::mem::take(&mut e.directive_forms).report(&mut report, &protocol::Ledger::default());
        let Some(Value::Array(rows)) = report.get("directive_skips") else {
            panic!("{report:?}")
        };
        assert_eq!(rows.len(), 1);
    });
}
