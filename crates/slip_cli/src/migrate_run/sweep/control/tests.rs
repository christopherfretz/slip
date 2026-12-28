use super::super::publication_tests;
use super::*;
use crate::migrate_run::issues::tests::{fold_with_movers, track};
use crate::migrate_run::judge::tests::with_basis;
use crate::migrate_run::judge_sites::tests::stale_reader;
use crate::migrate_run::{UnitRound, UnitTrack, issues};
use crate::verify_diagnostics::Evidence;
use slip_model::FileRef;
use slip_model::edits::{Reason, Side};
use slip_model::editset::{Cause, Refusal, SetState};
use slip_model::hash::content_digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule};
use slip_model::migrate::MigrateRule;
use slip_model::transform::Ownership;
use slip_reduce::ladder::{Insertion, Piece, Proposal};
use slip_refactor::relocate::requalify::PAIR_ORDER;
use slip_verify::run::IdenticalFold;
use slip_verify::run::migration::{CandidateReading, CandidateSite, PhysicalSite};
use std::collections::VecDeque;
use std::os::unix::ffi::OsStringExt as _;

const ENTITY: Digest = Digest([1; 32]);
/// The one reader of `publication_tests::checked`.
const READER: Digest = Digest([1; 32]);

fn at(lo: u64) -> Site {
    site(b"/src/n.cpp", lo, lo + 6)
}

fn write(text: &[u8]) -> Rung {
    Rung::replace(vec![Piece::Literal(text.to_vec())])
}

/// The site at 10 has two spellings beside its own one. `unit` is the rest
/// of its atomic group.
fn projection_in(unit: Vec<Site>) -> Projection {
    let mut pass = Sweep::default();
    pass.proposals.add(Proposal {
        site: at(10),
        rungs: vec![(0, write(b"acme")), (1, write(b"::acme"))],
        subjects: vec![ENTITY],
        unit,
    });
    pass.finish(&Offers::default(), &ContestTally::default())
}

fn projection() -> Projection {
    projection_in(vec![])
}

/// A rejected trial leaves nothing of its choices to the next one.
#[test]
fn wp584_restoring_a_frame_undoes_the_trial() {
    let mut p = projection();
    p.checked_slots.insert(at(10), SiteAnswer::Confirmed);
    p.trials.hard.insert(at(10));
    p.held.insert(ENTITY, Hold::shared(&at(10), READER));
    let frame = Frame::capture(&p);
    let first = p.ladders.clone();
    assert!(p.ladders.advance(&at(10)));
    p.paired.insert(at(10));
    p.guards.insert(at(10), (ENTITY, "guard".into()));
    p.splits.insert(at(10), BTreeSet::new());
    p.nominations.insert(at(10), BTreeSet::new());
    p.withdrawal.entities.insert(ENTITY);
    p.pins.insert(ENTITY);
    p.checked_slots.insert(at(10), SiteAnswer::Refuted);
    p.trials.hard.clear();
    p.trials.exhausted.insert(at(10));
    p.held = BTreeMap::from([(Digest([2; 32]), Hold::shared(&at(20), READER))]);
    p.last_round = 7;
    frame.restore(&mut p);
    assert_eq!(p.ladders, first);
    assert_eq!(p.checked_slots, BTreeMap::from([(at(10), SiteAnswer::Confirmed)]));
    assert!(p.paired.is_empty() && p.guards.is_empty() && p.splits.is_empty());
    assert!(p.nominations.is_empty() && p.withdrawal.entities.is_empty() && p.pins.is_empty());
    assert_eq!(p.trials.hard, BTreeSet::from([at(10)]));
    assert!(p.trials.exhausted.is_empty());
    assert_eq!(p.held.keys().collect::<Vec<_>>(), [&ENTITY]);
    assert_eq!(p.held[&ENTITY].site, at(10));
    assert_eq!(p.last_round, 7, "no trial owns the record of the run");
}

/// The site of a step has the same id in every projection.
#[test]
fn wp584_a_step_id_does_not_change_with_the_choice() {
    let mut p = projection();
    let [_, second] = [0, 1].map(|i| p.ladders.sites[&at(10)].rungs()[i].1.clone());
    let before = proposals::site_id(&p.ladders, &at(10), &second);
    assert!(p.ladders.retry(&at(10), &second));
    assert_eq!(p.ladders.sites[&at(10)].chosen(), &second);
    assert_eq!(proposals::site_id(&p.ladders, &at(10), &second), before);
}

/// A step that no image can take is left out with its reason. The site's
/// next step takes its place, and the other sites' steps are all offered.
#[test]
fn wp584_an_unavailable_step_does_not_hold_up_the_others() {
    let sites = [vec![10, 11], vec![20], vec![30, 31], vec![40]].map(VecDeque::from).to_vec();
    let mut asked = 0;
    let (taken, left) = proposals::fit(sites, |steps| {
        asked += 1;
        let bad = steps.iter().find(|s| [10, 40].contains(*s));
        Ok(bad.map(|s| format!("overlap at {s}")))
    })
    .unwrap();
    assert_eq!(taken, [11, 20, 30]);
    assert_eq!(left, [(10, "overlap at 10".into()), (40, "overlap at 40".into())]);
    assert!(asked > 1);
}

/// All steps are asked about at once, and a site without one is no error.
#[test]
fn wp584_steps_that_fit_take_one_question() {
    let sites = [vec![10, 11], vec![], vec![20]].map(VecDeque::from).to_vec();
    let mut asked = 0;
    let fits = proposals::fit(sites, |_| {
        asked += 1;
        Ok(None)
    });
    let (taken, left) = fits.unwrap();
    assert_eq!((taken, left.len(), asked), (vec![10, 20], 0, 1));
}

/// The engine over a basis without commands. It can judge nothing.
fn with_engine<R>(
    tracks: &[UnitTrack],
    movers: &[Digest],
    p: Projection,
    test: impl FnOnce(&mut Engine<'_, '_>) -> R,
) -> R {
    let fold = fold_with_movers(movers);
    with_basis("wp584-engine", |basis| {
        let basis = Basis { tracks, fold: &fold, ..*basis };
        with_engine_over(&basis, movers, p, &|_, _| panic!("no image is built"), test)
    })
}

fn with_engine_over<R>(
    basis: &Basis<'_>,
    movers: &[Digest],
    mut p: Projection,
    declare: &Declare<'_>,
    test: impl FnOnce(&mut Engine<'_, '_>) -> R,
) -> R {
    test(&mut Engine {
        p: &mut p,
        basis,
        offers: &Offers::default(),
        context: Context {
            table: &Physical::default(),
            rule: &MigrateRule::parse("legacy", "acme").unwrap(),
        },
        declare,
        driver: &mut Driver::default(),
        err: &mut Vec::new(),
        movers: movers.iter().copied().collect(),
        counts: Counts::default(),
        judges: 0,
        budget: 0,
        steps: BTreeMap::new(),
        written: BTreeSet::new(),
        inputs: BTreeMap::new(),
        unavailable: BTreeMap::new(),
        stopped: BTreeMap::new(),
        outside: BTreeSet::new(),
    })
}

/// WP-636. Two images with the same text are two images if other units stay
/// in them, so an answer for one is none for the other.
#[test]
fn wp636_two_staying_sets_with_one_text_have_two_ids() {
    let units = [Digest([1; 32]), Digest([2; 32])];
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"legacy".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"acme".to_vec()),
    };
    let files = Ownership { owned: vec![b"/".to_vec()], readonly: vec![], rebuilt: vec![] };
    let ids = with_basis("wp636-ids", |basis| {
        // The set without an edit: both images are the sources.
        let mut ordinary = EditSet::original_image(basis.plan_id, basis.ordinary.transform);
        let (text, path) = (b"int n;\n", basis.store.root().join("n.cpp"));
        std::fs::write(&path, text).unwrap();
        ordinary.files = vec![FileRef {
            path: path.into_os_string().into_vec(),
            size: text.len() as u64,
            content: content_digest(text),
        }];
        ordinary.state = SetState::Refused;
        ordinary.refusals = vec![Refusal {
            cause: Cause::NoEdit,
            file: None,
            lo: 0,
            hi: 0,
            reason: Reason::None,
            subject: None,
            display: None,
            macro_site: None,
            other: None,
            observers: 0,
            first: vec![],
        }];
        units.map(|unit| {
            let fold = fold_with_movers(&[unit]);
            let basis = Basis { fold: &fold, ordinary: &ordinary, ..*basis };
            let kept = |applied: &BTreeSet<Digest>, _: &BTreeSet<Digest>| {
                let kept = applied.iter().copied().collect();
                let declared = Declared::new(vec![rule.clone()], vec![], vec![], vec![]).unwrap();
                Ok(declared.with_kept(kept).unwrap().with_files(Some(files.clone())))
            };
            with_engine_over(&basis, &[unit], projection(), &kept, |engine| {
                engine.prepare(Some(ENTITY)).unwrap().map_err(|e| e.why).unwrap().id
            })
        })
    });
    assert_eq!((ids[0].plan, ids[0].overlay), (ids[1].plan, ids[1].overlay));
    assert_ne!(ids[0].declared, ids[1].declared);
    assert_ne!(ids[0], ids[1]);
}

fn paths(files: &[&str]) -> BTreeSet<Vec<u8>> {
    files.iter().map(|f| f.as_bytes().to_vec()).collect()
}

/// A reader without a list of its files may read every file that it read
/// before, and every file that an image has changed. So no step passes for
/// one that cannot reach it.
#[test]
fn wp584_a_reader_whose_files_are_not_known_may_read_any_changed_file() {
    let tracks = [track(READER, &["/src/a.h"]), track(Digest([2; 32]), &["/src/other.h"])];
    with_engine(&tracks, &[], projection(), |engine| {
        engine.written = paths(&["/src/b.h"]);
        assert_eq!(*engine.reads(READER, None), paths(&["/src/a.h", "/src/b.h"]));
        assert_eq!(*engine.reads(READER, Some(&paths(&["/src/c.h"]))), paths(&["/src/c.h"]));
        assert_eq!(*engine.reads(READER, None), paths(&["/src/a.h", "/src/b.h"]));
    });
}

/// What one comparison says of its one reader. Nothing is against it.
struct Case {
    track: UnitTrack,
    movers: Vec<Digest>,
    projection: Projection,
    report: slip_verify::run::Report,
    checked: MigrationReport,
    evidence: Evidence,
    judged: gate::Judged,
    reading: CandidateReading,
}

/// The rows of a reader: the reason, and the sites it names.
type Named = Vec<(&'static str, Vec<Site>)>;

fn answer(change: impl FnOnce(&mut Case)) -> (protocol::Reader, Named) {
    let mut judged = gate::Judged::default();
    judged.verdict.checked = true;
    let mut case = Case {
        track: track(READER, &["/src/n.cpp"]),
        movers: vec![],
        projection: projection(),
        report: publication_tests::report(),
        checked: publication_tests::checked(),
        evidence: Evidence {
            inputs: Some(BTreeMap::from([(READER, paths(&["/src/n.cpp"]))])),
            ..Evidence::new()
        },
        judged,
        reading: CandidateReading::Answer(SiteAnswer::Confirmed),
    };
    change(&mut case);
    let Case { track, movers, projection, report, checked, evidence, judged, reading } = case;
    let location =
        PhysicalSite { path: b"/src/n.cpp".to_vec(), pre_content: ENTITY, lo: 10, hi: 16 };
    let readers = Some(BTreeMap::from([(READER, reading)]));
    let overlay = Overlay {
        edits: ENTITY,
        files: vec![],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let image = gate::Compared {
        round: 1,
        overlay: &overlay,
        report: &report,
        checked: &checked,
        evidence: &evidence,
        slots: &[at(10)],
        sites: &[CandidateSite { location, ordinary: None, readers }],
    };
    let (mut requests, mut rows) = (compare::Requests::new(), compare::Rows::default());
    let mut answers = with_engine(&[track], &movers, projection, |engine| {
        engine.answers(&image, &judged, &mut requests, &mut rows)
    });
    let reader = answers.remove(&READER.0).unwrap();
    let named = rows.reasons().into_iter().map(|(row, reason)| {
        let asked = requests.iter().filter(|(_, by)| by[&READER.0].contains(&row));
        let sites: Vec<_> = asked.map(|(at, _)| at.clone()).collect();
        assert_eq!(sites.is_empty(), reader.untargeted.contains(&row), "{reason}");
        assert!(reader.rows.contains(&row), "{reason}");
        (reason, sites)
    });
    let named = named.collect();
    (reader, named)
}

/// An error can cause those after it, whatever ids their rows have.
#[test]
fn wp636_the_cause_of_a_stay_is_the_first_row_of_its_reader() {
    let error = |text: &str| json_obj(vec![("message", Value::Str(text.into()))]);
    for ids in [[[1; 32], [2; 32]], [[2; 32], [1; 32]]] {
        let mut rows = compare::Rows::default();
        for (row, text) in ids.into_iter().zip(["undeclared", "caused by it"]) {
            rows.add(READER, Digest(row), "diagnostic", error(text));
        }
        assert_eq!(rows.cause(READER), "diagnostic: undeclared");
    }
}

type Change = fn(&mut Case);

/// One fact at a time, with every other in the reader's favour.
#[test]
fn wp584_each_fact_against_a_reader_rejects_it() {
    let (reader, rows) = answer(|_| ());
    assert!(reader.accepted && rows.is_empty(), "{rows:?}");
    assert_eq!(*reader.inputs, paths(&["/src/n.cpp"]));
    let cases: [(&str, Change, &str, bool); 8] = [
        (
            "its files are not known",
            |c| c.evidence.inputs = Some(BTreeMap::new()),
            "no_verdict",
            false,
        ),
        (
            "it has no plan",
            |c| {
                let map_failure = Some("no map".into());
                c.track.rounds.push(UnitRound { map_failure, ..UnitRound::default() });
            },
            "map_failed",
            false,
        ),
        ("no answer", |c| _ = c.judged.verdict.missing.insert(READER), "no_verdict", false),
        ("no pre-image", |c| _ = c.judged.verdict.no_pre_image.insert(READER), "no_verdict", false),
        ("cut short", |c| _ = c.judged.blame.no_verdict.insert(READER), "no_verdict", false),
        (
            "another declaration at a slot",
            |c| _ = c.judged.bindings.insert(at(10), BTreeSet::from([READER])),
            "binding",
            true,
        ),
        (
            "a refuted reading",
            |c| c.reading = CandidateReading::Answer(SiteAnswer::Refuted),
            "binding",
            true,
        ),
        ("not parsed", |c| c.checked.parsed_readers.clear(), "no_verdict", false),
    ];
    for (name, change, reason, targeted) in cases {
        let (reader, rows) = answer(change);
        assert!(!reader.accepted, "{name}");
        let sites = if targeted { vec![at(10)] } else { vec![] };
        assert_eq!(rows, [(reason, sites)], "{name}");
    }
    // A reader that no edit reached needs no parse.
    let (reader, rows) = answer(|c| {
        c.checked.parsed_readers.clear();
        c.checked.observers[0].tier = MigrationTier::Unchanged;
    });
    assert!(reader.accepted && rows.is_empty(), "{rows:?}");
}

/// A reader that is left with both names of an entity is rejected, also if
/// no site has another spelling to offer it.
#[test]
fn wp584_a_split_without_a_site_to_step_rejects_its_reader() {
    let split = |p: Projection| {
        answer(|c| {
            c.movers = vec![ENTITY];
            c.projection = p;
            (c.report, c.checked, _) = stale_reader(READER, ENTITY);
        })
    };
    let mut single = Sweep::default();
    single.proposals.observe(at(10), &[ENTITY], Reason::MacroBody);
    let single = single.finish(&Offers::default(), &ContestTally::default());
    assert_eq!(single.ladders.sites[&at(10)].rungs().len(), 1);
    let none = Sweep::default().finish(&Offers::default(), &ContestTally::default());
    for (p, sites) in [(projection(), vec![at(10)]), (single, vec![]), (none, vec![])] {
        let (reader, rows) = split(p);
        assert!(!reader.accepted, "{rows:?}");
        assert_eq!(rows, [(issues::SPLIT, sites)]);
    }
}

/// No edit can cure a reader if one cause leaves a unit without a digest in
/// both images. A cause in one image only, or two different ones, can go away.
#[test]
fn wp636_a_reader_is_past_cure_for_the_same_cause_in_both_images() {
    use slip_model::verdict::{Finding, FindingKind, Site as Mark, Where};
    let finding = |kind, pre: &str, post: &str| Finding {
        kind,
        key: None,
        file: Vec::new(),
        pre: None,
        post: None,
        name: String::new(),
        location: Some(Where {
            pre: Mark { what: pre.into(), ..Mark::default() },
            post: Mark { what: post.into(), ..Mark::default() },
        }),
    };
    let (one, derived) = (FindingKind::Indeterminate, FindingKind::DerivedIndeterminate);
    let past = |findings: &[Finding]| compare::unverifiable(findings).map(|u| (u.why, u.differs));
    for (last, cause) in [
        (finding(one, "a", "a"), Some("a")),
        (finding(derived, "a", "a"), Some("a")),
        (finding(one, "", "collision"), None),
        (finding(derived, "a", "b"), None),
        (finding(one, "", ""), None),
    ] {
        let cause = |differs| cause.map(|why: &str| (why.to_owned(), differs));
        assert_eq!(past(std::slice::from_ref(&last)), cause(false));
        // A real difference, of a derived row too, is not lost.
        for kind in [FindingKind::Changed, FindingKind::DerivedChanged] {
            assert_eq!(past(&[finding(kind, "", ""), last.clone()]), cause(true));
        }
    }
}

fn measured(p: &Projection, failures: &[Site], requests: &[Site]) -> Measured {
    let rows = BTreeMap::from([(READER.0, protocol::Readers::from([ENTITY.0]))]);
    Measured {
        frame: Frame::capture(p),
        failures: failures.iter().cloned().collect(),
        units: BTreeMap::new(),
        around: BTreeMap::new(),
        errors: BTreeMap::new(),
        unverifiable: BTreeMap::new(),
        unread: BTreeMap::new(),
        requests: requests.iter().map(|at| (at.clone(), rows.clone())).collect(),
        rows: compare::Rows::default(),
        verdict: publication::Verdict::default(),
        refutations: vec![],
        evidence: Evidence::new(),
        publishes: false,
        unverified: vec![],
        unchanged: IdenticalFold::default(),
    }
}

/// The end of a search whose last image has the answer `m`.
fn ended(
    m: Measured,
    stop: protocol::Stop,
    forward_stop: &'static str,
) -> protocol::Outcome<(), Measured> {
    let id = protocol::ImageId { overlay: [0; 32], declared: [0; 32], plan: [0; 32] };
    let judgment = protocol::Judgment { evidence: m, readers: BTreeMap::new() };
    protocol::Outcome {
        control: Some(protocol::Control {
            image: (),
            id,
            judgment: Rc::new(judgment),
            accepted: BTreeSet::new(),
        }),
        ledger: protocol::Ledger::default(),
        generations: vec![],
        judgments: 1,
        reuses: 0,
        reader_retries: 0,
        states: vec![],
        stop,
        forward_stop,
        failure_readers: protocol::Readers::new(),
    }
}

const UNIT: Digest = Digest([2; 32]);

/// Whether a unit stays after `result`, and the pins that the fold was asked
/// about.
fn next_plan(
    p: &mut Projection,
    result: &protocol::Outcome<(), Measured>,
) -> (bool, Option<BTreeSet<Digest>>) {
    let asked = std::cell::RefCell::new(None);
    let again = with_basis("wp636-next-plan", |basis| {
        let refold = |pins: &BTreeSet<Digest>, _: &Driver| {
            *asked.borrow_mut() = Some(pins.clone());
            Ok(crate::migrate_run::census::Follows::new())
        };
        let basis = Basis { refold: Some(&refold), ..*basis };
        let (table, mut driver) = (Physical::default(), Driver::default());
        p.stay(result, &BTreeSet::from([UNIT]), &table, &basis, &mut driver, 1).is_some()
    });
    (again, asked.into_inner())
}

/// Only an image that was rejected, with no step left to try, asks for a unit
/// to stay. The answer names one in every case here.
#[test]
fn wp636_only_a_search_without_a_step_left_makes_a_unit_stay() {
    use protocol::Stop;
    let left = "nothing_to_propose";
    for (stop, forward_stop, again) in [
        (Stop::Rejected, left, true),
        (Stop::GateRejected, left, true),
        (Stop::Published, left, false),
        (Stop::Rejected, "judgments_disagreed", false),
        (Stop::GateRejected, "budget", false),
        (Stop::RegressionWithoutDifference, "regression_without_difference", false),
    ] {
        let mut p = projection();
        let around = BTreeMap::from([(UNIT, "finding")]);
        let m = Measured { around, ..measured(&p, &[], &[]) };
        let asked = again.then(|| BTreeSet::from([UNIT]));
        let result = ended(m, stop, forward_stop);
        assert_eq!(next_plan(&mut p, &result), (again, asked), "{stop:?} {forward_stop}");
    }
}

/// WP-793. No reader was rejected, but one could not answer for a place. The
/// unit that took its answer stays. If none is named, or the one that is does not
/// move, then the movers of that reader's own file stay. With one judgment left
/// all that it reads stays at once.
#[test]
fn wp793_a_reader_without_an_answer_makes_something_stay() {
    let named = |key| RecheckFailure::Unit(key);
    let own = Digest([7; 32]);
    for (why, judges, movers, stays) in [
        (named(UNIT), 0, [UNIT, own], UNIT),
        (named(UNIT), 0, [own, own], own),
        (RecheckFailure::Unavailable, 0, [UNIT, own], own),
        (named(UNIT), 1, [UNIT, own], own),
    ] {
        let mut p = projection();
        p.survey = blame::Survey::with_member(b"/src/m.cpp", own);
        let m = Measured { unread: BTreeMap::from([(READER, why)]), ..measured(&p, &[], &[]) };
        let result = ended(m, protocol::Stop::GateRejected, "nothing_to_propose");
        let round = with_basis("wp793-unread", |basis| {
            let refold =
                |_: &BTreeSet<Digest>, _: &Driver| Ok(crate::migrate_run::census::Follows::new());
            let tracks = [track(READER, &["/src/m.cpp"])];
            let basis = Basis { refold: Some(&refold), tracks: &tracks, ..*basis };
            let (table, mut driver) = (Physical::default(), Driver::default());
            p.stay(&result, &BTreeSet::from(movers), &table, &basis, &mut driver, judges)
        });
        assert!(round.is_some(), "{why:?}");
        assert_eq!(p.pins, BTreeSet::from([stays]), "{why:?}");
        let Value::Array(rows) = p.stayed().next().unwrap().1 else { panic!("{why:?}") };
        let files = rows[0].get("files").and_then(Value::as_array).unwrap();
        let words: Vec<_> = files.iter().map(|f| f.get("why").unwrap().as_str().unwrap()).collect();
        let expected: &[&str] = if stays == own { &["definition_recheck"] } else { &[] };
        assert_eq!(words, expected, "{why:?}");
    }
}

/// WP-793. The front end can name a unit that stays already. That holds nothing
/// more, so the movers of the reader's own file stay.
#[test]
fn wp793_a_named_unit_that_stays_already_leaves_the_file_to_stay() {
    let own = Digest([7; 32]);
    let mut p = projection();
    p.pins.insert(UNIT);
    p.survey = blame::Survey::with_member(b"/src/m.cpp", own);
    let unread = BTreeMap::from([(READER, RecheckFailure::Unit(UNIT))]);
    let m = Measured { unread, ..measured(&p, &[], &[]) };
    let result = ended(m, protocol::Stop::GateRejected, "nothing_to_propose");
    let round = with_basis("wp793-pinned", |basis| {
        let refold =
            |_: &BTreeSet<Digest>, _: &Driver| Ok(crate::migrate_run::census::Follows::new());
        let tracks = [track(READER, &["/src/m.cpp"])];
        let basis = Basis { refold: Some(&refold), tracks: &tracks, ..*basis };
        let (table, mut driver) = (Physical::default(), Driver::default());
        p.stay(&result, &BTreeSet::from([UNIT, own]), &table, &basis, &mut driver, 0)
    });
    assert!(round.is_some());
    assert_eq!(p.pins, BTreeSet::from([UNIT, own]));
}

/// WP-863 §4. What stays after each refusal of one reader, whose own file has
/// `OWN` and whose header has `READ`. The refusals name `0x10`, `0x11` and so on
/// for their symbols; one without a symbol says that the code differs.
fn stays_after(refusals: &[&[&str]]) -> Vec<Digest> {
    const OWN: Digest = Digest([7; 32]);
    const READ: Digest = Digest([8; 32]);
    let mut p = projection();
    p.survey = blame::Survey::with_members(&[(b"/src/m.cpp", OWN), (b"/src/h.h", READ)]);
    let units: Vec<_> = (0x10..).take(refusals.len()).map(|n| Digest([n; 32])).collect();
    let mut stayed = Vec::new();
    for (symbols, unit) in refusals.iter().zip(&units) {
        let mut refusal = crate::migrate_run::second::Refusal::default();
        refusal.movers.insert(*unit);
        refusal.nameless = symbols.iter().map(|s| (*s).to_owned()).collect();
        let unread = BTreeMap::from([(READER, RecheckFailure::Unavailable)]);
        let mut m = Measured { unread, ..measured(&p, &[], &[]) };
        m.verdict.emitted.insert(READER, refusal);
        let result = ended(m, protocol::Stop::GateRejected, "nothing_to_propose");
        let movers = units.iter().copied().chain([OWN, READ]);
        let movers = movers.filter(|unit| !p.pins.contains(unit)).collect();
        let before = p.pins.clone();
        let round = with_basis("wp863-stays", |basis| {
            let refold =
                |_: &BTreeSet<Digest>, _: &Driver| Ok(crate::migrate_run::census::Follows::new());
            let tracks = [track(READER, &["/src/m.cpp", "/src/h.h"])];
            let basis = Basis { refold: Some(&refold), tracks: &tracks, ..*basis };
            let (table, mut driver) = (Physical::default(), Driver::default());
            p.stay(&result, &movers, &table, &basis, &mut driver, 0)
        });
        assert!(round.is_some());
        let new: Vec<_> = p.pins.difference(&before).copied().collect();
        let [new] = new[..] else { panic!("{new:?}") };
        stayed.push(new);
    }
    stayed
}

/// WP-863 §4. A symbol without a name that is refused again was not cured by
/// what stayed for it: then its file stays, and then all that it reads. While
/// all symbols are new the units that they name stay, three times. Code that
/// differs has one such stay, and none after another.
#[test]
fn wp863_what_a_refusal_names_stays_while_its_symbols_are_new() {
    let stays = |refusals: &[&[&str]]| -> Vec<u8> {
        stays_after(refusals).into_iter().map(|unit| unit.0[0]).collect()
    };
    assert_eq!(stays(&[&["a"], &["a"], &["a"]]), [0x10, 7, 8]);
    assert_eq!(stays(&[&["a"], &["b"], &["a", "c"], &["d"]]), [0x10, 0x11, 7, 8]);
    assert_eq!(stays(&[&["a"], &["b"], &["c"], &["d"], &["e"]]), [0x10, 0x11, 0x12, 7, 8]);
    assert_eq!(stays(&[&[], &[], &["a"]]), [0x10, 7, 8]);
    assert_eq!(stays(&[&["a"], &[]]), [0x10, 7]);
    assert_eq!(stays(&[&[], &["a"], &["a"]]), [0x10, 0x11, 7]);
}

/// The next plan starts at the image that was rejected. A trial after it that
/// was refused leaves no pin and no spelling to that plan or to the report.
#[test]
fn wp636_a_refused_trial_leaves_nothing_to_the_next_plan() {
    let (pinned, tried) = (Digest([3; 32]), Digest([4; 32]));
    let mut p = projection();
    p.pins.insert(pinned);
    let units = BTreeMap::from([(UNIT, "finding")]);
    let m = Measured { units, ..measured(&p, &[], &[]) };
    let control = p.ladders.clone();
    assert!(p.ladders.advance(&at(10)));
    p.pins.insert(tried);
    let result = ended(m, protocol::Stop::Rejected, "nothing_to_propose");
    let kept = BTreeSet::from([UNIT, pinned]);
    assert_eq!(next_plan(&mut p, &result), (true, Some(kept.clone())));
    assert_eq!((&p.pins, &p.ladders), (&kept, &control));
}

/// If the fold refuses the plan in which the unit stays, the search's answer
/// stands: there is no next plan, no pin is left, and the report and the
/// printed text have the unit and the fold's own words. No program is known
/// since WP-791 that comes here.
#[test]
fn wp636_a_stay_that_the_fold_refuses_ends_the_run() {
    let words = "fold: unit_unknown: owned stay-set unit X is not in any members fact";
    let mut p = projection();
    let units = BTreeMap::from([(UNIT, "diagnostic")]);
    let m = Measured { units, ..measured(&p, &[], &[]) };
    let result = ended(m, protocol::Stop::Rejected, "nothing_to_propose");
    let asked = std::cell::RefCell::new(vec![]);
    let round = with_basis("wp636-refused-plan", |basis| {
        let refold = |pins: &BTreeSet<Digest>, _: &Driver| {
            asked.borrow_mut().push(pins.clone());
            Err(words.to_owned())
        };
        let basis = Basis { refold: Some(&refold), ..*basis };
        let (table, mut driver) = (Physical::default(), Driver::default());
        p.stay(&result, &BTreeSet::from([UNIT]), &table, &basis, &mut driver, 1)
    });
    assert_eq!(round, None);
    assert_eq!(asked.into_inner(), [BTreeSet::from([UNIT])]);
    assert!(p.pins.is_empty(), "{:?}", p.pins);
    let report: BTreeMap<_, _> = p.stayed().collect();
    assert_eq!(report["stays"], Value::Array(vec![]));
    let unit = |name| {
        json_obj(vec![
            ("key", Value::Str(UNIT.to_string())),
            ("name", name),
            ("reason", Value::Str("diagnostic".into())),
        ])
    };
    let refused = |name| {
        json_obj(vec![
            ("units", Value::Array(vec![unit(name)])),
            ("files", Value::Array(vec![])),
            ("why", Value::Str(words.into())),
        ])
    };
    // The table here has no names, so the line gets its unit's name by hand.
    assert_eq!(report["refused_stay"], refused(Value::Null));
    let control = json_obj(vec![
        ("stop", Value::Str("rejected".into())),
        ("judgments", json_u64(1)),
        ("refused_stay", refused(Value::Str("legacy::F".into()))),
    ]);
    let mut out = vec![];
    text(&mut out, &json_obj(vec![("judged_control", control)]), false);
    let expected =
        format!("judged control: rejected, 1 judgment(s)\ncannot stay legacy::F: {words}\n");
    assert_eq!(String::from_utf8(out).unwrap(), expected);
}

/// The spellings that `wanted` offers, by site.
fn offered(engine: &mut Engine<'_, '_>, m: &Measured, ledger: &protocol::Ledger) -> Vec<Vec<Rung>> {
    let wanted = engine.wanted(m, ledger);
    assert!(wanted.iter().flatten().all(|(delta, ..)| engine.steps.contains_key(delta)));
    wanted.into_iter().map(|steps| steps.into_iter().map(|(.., rung)| rung).collect()).collect()
}

/// A site steps to the spellings after the control's one, whether the image
/// or a single reader refuted it. The original is among them only without a
/// moving subject. A refuted or declined step is passed over.
#[test]
fn wp584_a_refuted_site_is_offered_the_spellings_that_are_left() {
    let ledger = protocol::Ledger::default();
    for movers in [&[ENTITY][..], &[]] {
        let p = projection();
        let by_image = measured(&p, &[at(10)], &[]);
        let by_reader = measured(&p, &[], &[at(10)]);
        with_engine(&[], movers, p, |engine| {
            let mut left = vec![write(b"::acme")];
            left.extend(movers.is_empty().then_some(Rung::Base));
            for m in [&by_image, &by_reader] {
                // What a trial left behind says nothing of the control.
                assert!(engine.p.ladders.advance(&at(10)));
                assert_eq!(offered(engine, m, &ledger), std::slice::from_ref(&left));
            }
            let refused = Unit::one(engine.wanted(&by_reader, &ledger)[0][0].0.clone());
            let mut ledger = protocol::Ledger::default();
            ledger.decline(&[refused], "tried");
            assert_eq!(offered(engine, &by_reader, &ledger), [&left[1..]]);
        });
    }
}

/// STATED LIMIT: a refuted site of an atomic group is offered nothing, nor
/// is one whose range crosses another write.
#[test]
fn wp584_limit_a_site_of_a_group_or_a_dropped_site_is_offered_no_step() {
    let group = projection_in(vec![at(30)]);
    assert!(group.ladders.sites[&at(10)].unit.is_some());
    let mut dropped = projection();
    dropped.ladders.dropped.insert(at(10), at(12));
    for p in [group, dropped] {
        let m = measured(&p, &[at(10)], &[at(10)]);
        with_engine(&[], &[ENTITY], p, |engine| {
            assert!(engine.wanted(&m, &protocol::Ledger::default()).is_empty());
            assert!(engine.steps.is_empty());
        });
    }
}

/// A trial is the control and its own steps. A step whose name is not what
/// it writes is no step.
#[test]
fn wp584_a_trial_is_the_control_and_its_own_steps() {
    let p = projection();
    let m = measured(&p, &[at(10)], &[]);
    let control = p.ladders.clone();
    with_engine(&[], &[ENTITY], p, |engine| {
        let step = engine.wanted(&m, &protocol::Ledger::default())[0][0].0.clone();
        assert!(engine.apply(&m.frame, std::iter::once(&step)));
        assert_eq!(engine.p.ladders.sites[&at(10)].chosen(), &write(b"::acme"));
        assert!(engine.apply(&m.frame, std::iter::empty()));
        assert_eq!(engine.p.ladders, control);
        let Delta::Step { site, .. } = step else { panic!("{step:?}") };
        let wrong = Delta::Step { site, write: ENTITY.0 };
        assert!(!engine.apply(&m.frame, std::iter::once(&wrong)), "never offered");
        engine.steps.insert(wrong.clone(), (at(10), write(b"::acme")));
        assert!(!engine.apply(&m.frame, std::iter::once(&wrong)), "another content");
    });
}

/// The unit of a step names the readers that asked for it, and their rows.
#[test]
fn wp584_a_step_names_the_readers_that_asked_for_it() {
    let m = measured(&projection(), &[], &[at(10)]);
    let delta = Delta::Step { site: ENTITY.0, write: ENTITY.0 };
    assert_eq!(m.unit(delta.clone(), &at(10)).requesters, m.requests[&at(10)]);
    assert!(m.unit(delta, &at(20)).requesters.is_empty());
}

/// The original text is a step for the target of a using-directive and for the
/// slot of its companion. A wrap that opens or closes at the same byte writes
/// half of a pair of braces, and leaving one half out is no step.
#[test]
fn wp603_a_wrap_beside_a_directive_is_not_its_companion() {
    let path = b"/src/n.cpp".to_vec();
    let mut table = Physical::default();
    let target = BTreeSet::from([(16, 22, ENTITY, false)]);
    table.directives.insert(path.clone(), BTreeMap::from([((0, 23), target)]));
    let slot = |at, (side, rank)| {
        proposals::directive(
            &table,
            &Site::Insert(Insertion { path: path.clone(), at, side, rank }),
        )
    };
    assert!(proposals::directive(&table, &at(16)));
    assert!(!proposals::directive(&table, &at(23)));
    assert!(slot(23, PAIR_ORDER));
    assert!(!slot(22, PAIR_ORDER));
    assert!(!slot(23, (Side::Before, 0)));
    assert!(!slot(23, (Side::After, 0)));
}

/// The readers are in the summary by their ids. In the text they are by path:
/// the first that was rejected, and the files that hold back the same.
#[test]
fn wp636_the_text_has_the_rejected_readers_by_path() {
    let ladders = br#"{"judged_control": {"stop": "published", "judgments": 1, "stays": [{
        "units": [],
        "files": [{"main": "b.cpp", "reason": "inputs", "why": "of b", "held": 1},
                  {"main": "a.cpp", "reason": "inputs", "why": "of a", "held": 1},
                  {"main": "c.cpp", "reason": "file", "why": "of c", "held": 2}],
        "unpublished": {"readers": [{"main": "b.cpp"}, {"main": "a.cpp"}, {"main": "c.cpp"}]}}]}}"#;
    let ladders = slip_model::json::parse(ladders).unwrap();
    let printed = |unchanged| {
        let mut out = Vec::new();
        text(&mut out, &ladders, unchanged);
        String::from_utf8(out).unwrap()
    };
    let stays = "stays all of c.cpp: 2 mover(s) held back, of c\n\
                 stays all that a.cpp reads: 1 mover(s) held back, of a\n\
                 stays all that b.cpp reads: 1 mover(s) held back, of b\n";
    let nothing = "judged control: nothing to publish, 1 judgment(s)\nfirst rejected a.cpp: of a\n";
    assert_eq!(printed(true), format!("{nothing}{stays}"));
    assert_eq!(printed(false), format!("judged control: published, 1 judgment(s)\n{stays}"));
}
