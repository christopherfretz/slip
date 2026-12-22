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
    Different,
}

#[derive(Default)]
struct Case {
    names: Vec<Vec<Vec<u8>>>,
    owners: Vec<(u64, u64, Digest, bool)>,
    subjects: Vec<Digest>,
    extra_rung: bool,
    companion: Option<Companion>,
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
        let text: &[u8] = match companion {
            Companion::Different => b"using namespace ::other;",
            _ => b"using namespace ::acme;",
        };
        let insertion = Rung::Write {
            pieces: vec![Piece::Literal(text.to_vec())],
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
    if matches!(case.companion, Some(Companion::Separate | Companion::Different)) {
        let slot = p.ladders.sites.keys().find(|s| matches!(s, Site::Insert(_))).unwrap().clone();
        assert!(p.ladders.advance(&slot));
    }
    p.ladders.nominations.insert(range.clone(), READER);
    let origin = (HEADER.to_vec(), 0);
    p.survey.directives.insert(origin.clone(), case.names.into_iter().collect());
    p.survey.directive_uses.entry(origin).or_default();
    p
}

fn exercise(case: Case, test: impl FnOnce(&mut Engine<'_, '_>, &Site)) {
    with_table(case, Physical::default(), test);
}

fn with_table(mut case: Case, mut table: Physical, test: impl FnOnce(&mut Engine<'_, '_>, &Site)) {
    let at = site(HEADER, 16, 22);
    table
        .directives
        .entry(HEADER.to_vec())
        .or_default()
        .insert((0, 23), std::mem::take(&mut case.owners).into_iter().collect());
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

mod witnesses;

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

// Each end of the replacement must be the owner's own.
#[test]
fn wp558_an_owner_that_ends_elsewhere_excludes_the_trial() {
    inapplicable(Case { owners: vec![(16, 21, KEY, false)], ..pair() });
}

#[test]
fn wp558_a_nomination_of_another_namespace_excludes_the_trial() {
    inapplicable(Case { names: vec![vec![b"other".to_vec()]], ..pair() });
}

#[test]
fn wp558_a_site_without_its_own_nomination_or_lookup_record_has_no_trial() {
    exercise(pair(), |e, at| {
        assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
        let nominations = std::mem::take(&mut e.p.ladders.nominations);
        assert!(e.directive_form(at).is_none());
        e.p.ladders.nominations = nominations;
        e.p.survey.directive_uses.clear();
        assert!(e.directive_form(at).is_none());
    });
}

// The caret check knows the first identifier only. A longer old path
// has no trial even when everything else about the pair agrees.
#[test]
fn wp558_a_nested_old_root_excludes_the_trial() {
    static RULE: std::sync::LazyLock<MigrateRule> =
        std::sync::LazyLock::new(|| MigrateRule::parse("legacy::v1", "acme").unwrap());
    exercise(pair(), |e, at| {
        let mut offers = Proposals::default();
        offers.add(Proposal {
            site: at.clone(),
            rungs: vec![(1, literal(b"::legacy::v1; using namespace ::acme"))],
            subjects: vec![KEY],
            unit: vec![],
        });
        let mut ladders = offers.reduce(|_, _| Base { rank: 0, start: true });
        assert!(ladders.advance(at));
        e.p.ladders.sites.insert(at.clone(), ladders.sites.remove(at).unwrap());
        let origin = (HEADER.to_vec(), 0);
        e.p.survey.directives.insert(origin, BTreeSet::from([RULE.from.clone()]));
        e.context.rule = &RULE;
        assert!(e.directive_form(at).is_none());
    });
}

// Other directives of the file, on either side, are not the owner.
#[test]
fn wp558_neighbouring_directives_do_not_hide_the_owner() {
    let mut table = Physical::default();
    let rows = table.directives.entry(HEADER.to_vec()).or_default();
    rows.insert((0, 5), BTreeSet::from([(2, 4, OTHER, false)]));
    rows.insert((30, 53), BTreeSet::from([(46, 52, OTHER, false)]));
    with_table(pair(), table, |e, at| {
        assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
    });
}

#[test]
fn wp558_a_single_target_nomination_is_not_the_pair() {
    // A reader with no earlier opening can nominate just the new name.
    // Its owner, rank and rung count still match the generated pair.
    exercise(pair(), |e, at| {
        let mut offers = Proposals::default();
        offers.add(Proposal {
            site: at.clone(),
            rungs: vec![(1, literal(b"::acme"))],
            subjects: vec![KEY],
            unit: vec![],
        });
        let mut ladders = offers.reduce(|_, _| Base { rank: 0, start: true });
        assert!(ladders.advance(at));
        e.p.ladders.sites.insert(at.clone(), ladders.sites.remove(at).unwrap());
        assert_eq!(e.p.ladders.sites[at].number(), 1);
        assert_eq!(e.p.ladders.sites[at].rungs().len(), 2);
        assert!(e.directive_form(at).is_none());
    });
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
fn wp558_a_pair_without_its_subject_excludes_the_trial() {
    inapplicable(Case { subjects: vec![], ..pair() });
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

#[test]
fn wp558_a_different_insertion_at_the_semicolon_withholds_the_trial() {
    exercise(Case { companion: Some(Companion::Different), ..pair() }, |e, at| {
        assert!(matches!(
            e.directive_form(at),
            Some(Form::Blocked("incompatible_directive_insertion"))
        ));
    });
}

// An insertion offered at this semicolon but not in the image is no
// companion: there is nothing to retire and nothing incompatible.
#[test]
fn wp558_an_idle_insertion_does_not_withhold_the_trial() {
    exercise(Case { companion: Some(Companion::Separate), ..pair() }, |e, at| {
        let slot = e.p.ladders.sites.keys().find(|s| matches!(s, Site::Insert(_))).unwrap().clone();
        e.p.ladders.undo(&slot);
        assert_eq!(e.p.ladders.sites[&slot].number(), 0);
        assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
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
        assert_eq!(e.directive_forms.blocked[at], "no_common_directive_form");
        let accepted = control(e, at, false);
        e.directive_forms.observe(&accepted);
        let mut report = json_obj(vec![]);
        std::mem::take(&mut e.directive_forms).report(&mut report, &protocol::Ledger::default());
        assert!(report.get("directive_skips").is_none());
    });
}

// A site whose rejection is not a miss of the old name gets no retry,
// and an offered retry carries the readers that asked for it.
#[test]
fn wp558_only_a_missing_root_is_retried_for_its_requesters() {
    exercise(pair(), |e, at| {
        let (mut c, unit) = propose(e, at);
        assert_eq!(unit.requesters, c.judgment.evidence.requests[at]);
        Rc::get_mut(&mut c.judgment).unwrap().evidence.missing_roots.clear();
        let units = e.next_units(&c, &protocol::Ledger::default());
        assert!(units.iter().all(|u| u.deltas.is_disjoint(&unit.deltas)));
    });
}

// The write replaces the whole ladder of its site, which only a free
// site allows. It keeps the subject that the site already had.
#[test]
fn wp558_a_joined_or_dropped_site_has_no_trial() {
    exercise(pair(), |e, at| {
        let Some(Form::NewOnly(write, None)) = e.directive_form(at) else { panic!() };
        assert_eq!(write.after.subjects, write.before.subjects);
        e.p.ladders.sites.get_mut(at).unwrap().unit = Some(OTHER);
        let c = control(e, at, true);
        assert!(e.next_units(&c, &protocol::Ledger::default()).is_empty());
        e.p.ladders.sites.get_mut(at).unwrap().unit = None;
        e.p.ladders.dropped.insert(at.clone(), site(HEADER, 20, 30));
        let c = control(e, at, true);
        assert!(e.next_units(&c, &protocol::Ledger::default()).is_empty());
        e.p.ladders.dropped.clear();
        propose(e, at);
    });
}

#[test]
fn wp558_the_duplicate_retires_and_returns_with_the_step() {
    exercise(Case { companion: Some(Companion::Separate), ..pair() }, |e, at| {
        let slot = e.p.ladders.sites.keys().find(|s| matches!(s, Site::Insert(_))).unwrap().clone();
        let before = e.p.ladders.sites.clone();
        let c = control(e, at, true);
        let units = e.next_units(&c, &protocol::Ledger::default());
        let [unit] = units.as_slice() else { panic!("{units:?}") };
        assert_eq!(unit.deltas.len(), 2);
        assert!(e.apply_units(&c, &units));
        assert_eq!(e.p.ladders.sites[at].chosen(), &literal(b"::acme"));
        assert_eq!(e.p.ladders.sites[&slot].number(), 0);
        let mut accepted = control(e, at, false);
        accepted.accepted.insert(unit.deltas.clone());
        let target = Box::new(unit.deltas.first().unwrap().clone());
        assert!(e.apply_units(&accepted, &[Unit::one(Delta::Withdraw { target })]));
        assert_eq!(e.p.ladders.sites, before);
    });
}

// The refusal belongs to the trial's own bytes and to a rejected reader
// that asks at this site. Any one such reader is enough.
#[test]
fn wp558_only_the_trial_and_its_rejected_requesters_record_a_refusal() {
    exercise(pair(), |e, at| {
        let (c, unit) = propose(e, at);
        // The image still holds the pair.
        e.directive_forms.observe(&c);
        assert!(e.directive_forms.blocked.is_empty());
        assert!(e.apply_units(&c, &[unit]));
        let refused = |e: &mut Engine<'_, '_>, edit: &dyn Fn(&mut Measured)| {
            let mut c = control(e, at, true);
            edit(&mut Rc::get_mut(&mut c.judgment).unwrap().evidence);
            e.directive_forms.observe(&c);
            e.directive_forms.blocked.remove(at)
        };
        assert_eq!(refused(e, &|_| {}), Some("no_common_directive_form"));
        assert_eq!(refused(e, &|m| m.requests.clear()), None);
        assert_eq!(refused(e, &|m| m.verdict.rejected.clear()), None);
        for answered in [[1; 32], [99; 32]] {
            let both = |m: &mut Measured| {
                m.requests.get_mut(at).unwrap().insert(answered, BTreeSet::from([OTHER.0]));
            };
            assert_eq!(refused(e, &both), Some("no_common_directive_form"));
        }
        // Another image says nothing about a refusal already recorded.
        let rejected = control(e, at, true);
        e.directive_forms.observe(&rejected);
        e.p.ladders.undo(at);
        let undone = control(e, at, false);
        e.directive_forms.observe(&undone);
        assert_eq!(e.directive_forms.blocked[at], "no_common_directive_form");
    });
}

/// Two readers judge the unit once. The one that passed before rejects it,
/// so the search returns a ledger with a refutation of exactly this unit.
struct Refuses(Unit);

type Bytes = BTreeMap<Vec<u8>, protocol::Digest>;

impl protocol::Driver for Refuses {
    type Image = Bytes;
    type Evidence = ();
    type Error = std::convert::Infallible;

    fn identity(&self, image: &Bytes) -> protocol::ImageId {
        let overlay = image.get(HEADER).copied().unwrap_or_default();
        protocol::ImageId { plan: [0; 32], overlay, declared: [0; 32] }
    }

    fn files<'a>(&self, image: &'a Bytes) -> &'a Bytes {
        image
    }

    fn judge(&mut self, image: &Bytes) -> std::result::Result<protocol::Judgment<()>, Self::Error> {
        let reader = |accepted| protocol::Reader {
            accepted,
            inputs: Rc::new(BTreeSet::from([HEADER.to_vec()])),
            ..Default::default()
        };
        let readers =
            BTreeMap::from([(READER.0, reader(false)), (OTHER.0, reader(image.is_empty()))]);
        Ok(protocol::Judgment { evidence: (), readers })
    }

    fn gate(&self, _: &protocol::Judgment<()>) -> bool {
        unreachable!()
    }

    fn retry(
        &mut self,
        _: &Bytes,
        _: protocol::Digest,
        _: &protocol::Judgment<()>,
    ) -> std::result::Result<protocol::Retry<()>, Self::Error> {
        unreachable!()
    }

    fn propose(
        &mut self,
        _: &protocol::Control<Bytes, ()>,
        _: &protocol::Ledger,
    ) -> std::result::Result<Vec<Unit>, Self::Error> {
        Ok(vec![self.0.clone()])
    }

    fn project(
        &mut self,
        _: &protocol::Control<Bytes, ()>,
        _: &[Unit],
    ) -> std::result::Result<Option<Bytes>, Self::Error> {
        Ok(Some(Bytes::from([(HEADER.to_vec(), [1; 32])])))
    }

    fn retreat(
        &mut self,
        _: &protocol::Control<Bytes, ()>,
    ) -> std::result::Result<Option<Bytes>, Self::Error> {
        Ok(None)
    }
}

fn refuted_ledger(unit: &Unit) -> protocol::Ledger {
    let readers = BTreeSet::from([READER.0, OTHER.0]);
    let Ok(out) = protocol::run(&mut Refuses(unit.clone()), Bytes::new(), readers, 20, 1);
    assert!(unit.deltas.iter().all(|d| !out.ledger.available(d)));
    out.ledger
}

/// The reader sees a plain opening of the old root at a directive at file
/// scope. An empty opening before the directive is then an ordinary repair.
fn with_anchor(test: impl FnOnce(&mut Engine<'_, '_>, &Site)) {
    use slip_reduce::fold::Nominee;
    let mut table = Physical::default();
    let nominee = Nominee {
        token_end: 5,
        inline: vec![false],
        members: Some(BTreeSet::new()),
        ..Nominee::default()
    };
    table
        .nominees
        .entry(HEADER.to_vec())
        .or_default()
        .insert((0, 23), BTreeMap::from([(READER, BTreeSet::from([nominee]))]));
    with_table(pair(), table, test);
}

fn assert_anchor(units: &[Unit], requesters: &BTreeMap<protocol::Digest, BTreeSet<[u8; 32]>>) {
    let [unit] = units else { panic!("{units:?}") };
    assert!(
        unit.deltas.iter().any(|d| matches!(d, Delta::Insert { kind: "namespace_anchor", .. }))
    );
    assert_eq!(&unit.requesters, requesters);
}

// The new spelling comes alone while it is untried. Once the ledger has
// refuted it, the site falls back to the repair that it had all along.
#[test]
fn wp558_a_refuted_new_name_leaves_the_ordinary_repair() {
    with_anchor(|e, at| {
        let (c, unit) = propose(e, at);
        let units = e.next_units(&c, &refuted_ledger(&unit));
        assert_anchor(&units, &c.judgment.evidence.requests[at]);
    });
}

#[test]
fn wp558_a_withheld_new_name_leaves_the_ordinary_repair() {
    with_anchor(|e, at| {
        e.p.survey.directive_uses.get_mut(&(HEADER.to_vec(), 0)).unwrap().unkeyed = true;
        let c = control(e, at, true);
        let units = e.next_units(&c, &protocol::Ledger::default());
        assert_eq!(e.directive_forms.blocked[at], "old_directive_view_in_use");
        assert_anchor(&units, &c.judgment.evidence.requests[at]);
    });
}
