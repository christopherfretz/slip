//! `spec/landed/migrate/WP-1072.md` §1 and §2: what a judgment says in which one reader has
//! no verdict.
use super::*;
use crate::args::DigestUse;
use crate::migrate_run::issues::tests::{fold_with_movers, track};
use crate::migrate_run::judge::tests::with_basis;
use crate::migrate_run::judge_sites::tests::verified_reader;
use crate::migrate_run::second::tests::over;
use crate::migrate_run::sweep::{ContestTally, Offers, Physical, Sweep, site};
use slip_model::declared::Declared;
use slip_model::migrate::MigrateRule;
use slip_model::outcome_digest::UnitVerdict;
use slip_model::overlay::{Content, Obligation, OverlayFile, OverlaySpan};
use slip_model::spellings::{Failed, Span, Spellings};
use slip_model::verdict::{Finding, FindingKind, VerdictKind};
use slip_model::{FileRef, Shard, Status};
use slip_reduce::ladder::{Piece, Proposal, Rung};
use slip_verify::run::migration::{CandidateReading, JudgeInput, OrdinarySlots, SlotUse};
use slip_verify::run::migration::{MigrationReport, PhysicalSite};
use slip_verify::run::{Header, MapShard, Report};

const HEARD: Digest = Digest([1; 32]);
const LOST: Digest = Digest([2; 32]);
/// A second reader of what `HEARD` reads.
const ALSO: Digest = Digest([9; 32]);
const ENTITY: Digest = Digest([5; 32]);
const PLAN: Digest = Digest([6; 32]);
const DECLARED: Digest = Digest([7; 32]);
const IMAGE: Digest = Digest([8; 32]);
const OLD: Digest = Digest([3; 32]);
const NEW: Digest = Digest([4; 32]);

/// The places: one that only the reader with a verdict reads, two that both read, and one
/// that only the other reader reads.
const PLACES: [(&str, u64); 4] =
    [("/src/m.h", 10), ("/src/n.h", 10), ("/src/n.h", 20), ("/src/o.h", 10)];
const FILES: [&str; 3] = ["/src/m.h", "/src/n.h", "/src/o.h"];

fn at(place: usize) -> Site {
    let (path, lo) = PLACES[place];
    site(path.as_bytes(), lo, lo + 6)
}

fn post(lo: u64) -> (u64, u64) {
    // Six bytes of the text before are four in the image.
    let lo = lo - lo.saturating_sub(10) / 10 * 2;
    (lo, lo + 4)
}

/// The image of the first `n` places.
fn overlay(n: usize) -> Overlay {
    let places = &PLACES[..n];
    let changed = |path: &&&str| places.iter().any(|(file, _)| file == *path);
    let files = FILES.iter().filter(changed).map(|path| {
        let spans = places.iter().filter(|(file, _)| file == path).map(|&(_, lo)| {
            let (post_lo, post_hi) = post(lo);
            OverlaySpan { pre_lo: lo, pre_hi: lo + 6, post_lo, post_hi }
        });
        OverlayFile {
            path: path.as_bytes().to_vec(),
            pre: Content { size: 40, content: OLD },
            post: Content { size: 36, content: NEW },
            spans: spans.collect(),
        }
    });
    let spellings = places.iter().map(|&(path, lo)| {
        let file = FILES.iter().position(|f| *f == path).unwrap() as u64;
        let (lo, hi) = post(lo);
        Obligation { file, lo, hi, key: ENTITY }
    });
    let out = Overlay {
        edits: OLD,
        files: files.collect(),
        spellings: spellings.collect(),
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    out.validate().unwrap();
    out
}

/// What a reader has against the place whose name it finds to be another one.
#[derive(Clone, Copy)]
struct Against {
    /// The entity that it finds there.
    found: Option<Digest>,
    /// Verify has a finding against the entity of the name too.
    finding: bool,
}

const FINDING: Against = Against { found: Some(LOST), finding: true };

/// A reader of the first two files. `failed` is the place whose name it finds to be
/// another one.
fn heard(id: Digest, header: &Header, failed: Option<usize>, against: Against) -> Shard {
    let input = |path: &str| FileRef { path: path.into(), size: 36, content: NEW };
    let mut shard = verified_reader(id, header, IMAGE, &input(FILES[0]), true);
    shard.inputs = Some(vec![input(FILES[0]), input(FILES[1])]);
    let held = (0..3).filter(|place| Some(*place) != failed);
    shard.spellings = Some(Spellings {
        seen: 3,
        held: held.map(|first| Span { first: first as u64, count: 1 }).collect(),
        failed: failed
            .map(|index| Failed { index: index as u64, found: against.found, name: "f".into() })
            .into_iter()
            .collect(),
        incomplete: vec![],
    });
    if let Some(place) = failed.filter(|_| against.finding) {
        for counter in &mut shard.counters {
            if matches!(&*counter.name, "verify.findings" | "verify.findings.changed") {
                counter.value = 1;
            }
        }
        let verdict = shard.verdict.as_mut().unwrap();
        verdict.kind = VerdictKind::Mismatch;
        verdict.total = 1;
        verdict.findings = vec![Finding {
            kind: FindingKind::Changed,
            key: Some(ENTITY),
            file: PLACES[place].0.into(),
            pre: Some(OLD),
            post: Some(NEW),
            name: "f".into(),
            location: None,
        }];
    }
    // Two spans side by side are one.
    let spellings = shard.spellings.as_mut().unwrap();
    let mut spans: Vec<Span> = vec![];
    for span in spellings.held.drain(..) {
        match spans.last_mut() {
            Some(last) if last.first + last.count == span.first => last.count += span.count,
            _ => spans.push(span),
        }
    }
    spellings.held = spans;
    shard.validate().unwrap();
    shard
}

/// The reader of the last two files. Verify compared nothing for it.
fn lost(header: &Header) -> Shard {
    let input = |path: &str| FileRef { path: path.into(), size: 36, content: NEW };
    let mut shard = verified_reader(LOST, header, IMAGE, &input(FILES[1]), true);
    shard.inputs = Some(vec![input(FILES[1]), input(FILES[2])]);
    shard.spellings = None;
    let verdict = shard.verdict.as_mut().unwrap();
    verdict.kind = VerdictKind::Unverifiable;
    verdict.pre = Digest([0; 32]);
    verdict.reason = "pre-image: its digests are not those of the map shard".into();
    shard.validate().unwrap();
    shard
}

/// What the gate says of the image, and the answers that the search keeps.
struct Said {
    judged: Judged,
    slots: BTreeMap<Site, SiteAnswer>,
    checked: MigrationReport,
}

/// One judgment by these readers. They are asked for the places that they read.
fn judge(readers: &[Digest], failed: Option<usize>, judged_control: bool) -> Said {
    let uses = DigestUse::Off;
    judge_by(readers, failed, (judged_control, uses), |_| FINDING, BTreeMap::new())
}

/// The same with what each reader has against the place, and what the digest says of it.
fn judge_by(
    readers: &[Digest],
    failed: Option<usize>,
    (judged_control, uses): (bool, DigestUse),
    against: impl Fn(Digest) -> Against,
    over: BTreeMap<Digest, Over>,
) -> Said {
    let declared = Declared::none();
    let header = Header {
        plan: PLAN,
        round: 1,
        declared: DECLARED,
        rules: declared.rules_id(),
        image: vec![],
        limit: 8,
        locate: 0,
        plan_observers: readers.len() as u64,
        run: b"/store/verify.run".to_vec(),
    };
    let overlay = overlay(if readers.contains(&LOST) { 4 } else { 3 });
    let mut report = Report::new(header.clone(), &declared);
    report.enable_migration_verdicts();
    report.enable_ladder_findings();
    report.overlay(IMAGE, &overlay);
    for (n, id) in readers.iter().enumerate() {
        let shard =
            if *id == LOST { lost(&header) } else { heard(*id, &header, failed, against(*id)) };
        let pre = Some(MapShard::Read { status: Status::Ok, id: Digest([7; 32]) });
        report.add_at(n as u64, id, b"/src/a.cpp", Some(&shard), pre);
    }
    let read = |id: Digest, place: usize| if id == LOST { place > 0 } else { place < 3 };
    let places: Vec<_> =
        (0..PLACES.len()).filter(|&n| readers.iter().any(|&id| read(id, n))).collect();
    let sites: Vec<_> = places
        .iter()
        .map(|&n| {
            let (path, lo) = PLACES[n];
            let (post_lo, post_hi) = post(lo);
            let asked = readers.iter().filter(|&&id| read(id, n));
            CandidateSite {
                location: PhysicalSite { path: path.into(), pre_content: OLD, lo, hi: lo + 6 },
                ordinary: Some(OrdinarySlots {
                    lo: post_lo,
                    hi: post_hi,
                    indices: BTreeMap::from([(n, SlotUse::CandidateOnly)]),
                    also: BTreeSet::new(),
                }),
                readers: Some(asked.map(|&id| (id, CandidateReading::Slot(n))).collect()),
            }
        })
        .collect();
    let slots: Vec<_> = places.iter().map(|&n| at(n)).collect();
    let input =
        JudgeInput { plan: PLAN, declared: DECLARED, round: 1, overlay: IMAGE, sites: &sites };
    let checked = report.migration_verdicts_heard(input, &BTreeSet::new()).unwrap();
    let tracks = [track(HEARD, &FILES[..2]), track(LOST, &FILES[1..]), track(ALSO, &FILES[..2])];
    let tracks: Vec<_> = tracks.into_iter().filter(|t| readers.contains(&t.observer)).collect();
    let fold = fold_with_movers(&[]);
    let mut verdict =
        publication::verdict_of(&report, &checked, &overlay, 1, BTreeSet::new(), (&fold, &tracks));
    verdict.over = over;
    let mut pass = Sweep::default();
    for site in &slots {
        pass.proposals.add(Proposal {
            site: site.clone(),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects: vec![ENTITY],
            unit: vec![],
        });
    }
    let mut p = pass.finish(&Offers::default(), &ContestTally::default());
    with_basis("wp1072-gate", |basis| {
        let mut args = basis.args.clone();
        (args.judged_control, args.outcome_digest) = (judged_control, uses);
        let mut plan = basis.plan.clone();
        plan.observers.truncate(readers.len());
        let basis = Basis { args: &args, plan: &plan, tracks: &tracks, ..*basis };
        let context = Context {
            table: &Physical::default(),
            rule: &MigrateRule::parse("legacy", "acme").unwrap(),
        };
        let image = Compared {
            round: 1,
            overlay: &overlay,
            report: &report,
            checked: &checked,
            evidence: &Evidence::new(),
            slots: &slots,
            sites: &sites,
        };
        let judged = p.judge(&basis, context, &BTreeSet::from([ENTITY]), &image, verdict);
        Said { judged, slots: p.checked_slots.clone(), checked }
    })
}

/// §1: with a reader without a verdict, the others are blamed for the same places and the
/// same units as if it were not there.
#[test]
fn wp1072_the_readers_with_a_verdict_are_attributed_as_without_the_lost_one() {
    let blamed = |said: &Said| {
        let blame = &said.judged.blame;
        (
            blame.sites.keys().cloned().collect::<Vec<_>>(),
            blame.failures.clone(),
            blame.units.clone(),
            blame.around.clone(),
            blame.finding_sites.clone(),
            said.judged.refuted.keys.clone(),
            said.judged.refuted.readers.clone(),
            said.judged.bindings.clone(),
        )
    };
    for failed in 0..3 {
        let alone = judge(&[HEARD], Some(failed), true);
        let both = judge(&[HEARD, LOST], Some(failed), true);
        assert_eq!(blamed(&both), blamed(&alone), "place {failed}");
        assert!(both.judged.blame.failures.contains_key(&at(failed)));
        assert_eq!(both.judged.blame.around.keys().collect::<Vec<_>>(), [&ENTITY]);
        assert_eq!(both.judged.bindings.keys().collect::<Vec<_>>(), [&at(failed)]);
        assert_eq!(both.slots[&at(failed)], SiteAnswer::Refuted);
        assert_eq!(both.judged.verdict.rejected.keys().collect::<Vec<_>>(), [&HEARD]);
        assert_eq!(both.judged.stop, None);
        assert_eq!(alone.judged.blame.no_verdict, BTreeSet::new());
        assert_eq!(both.judged.blame.no_verdict, BTreeSet::from([LOST]));
        assert_eq!(both.judged.verdict.missing, BTreeSet::from([LOST]));
    }
}

/// §2: such a judgment refutes nothing by the lost reader, and it confirms no place that
/// this reader reads. A place that only the others read is confirmed as before.
#[test]
fn wp1072_a_lost_reader_alone_refutes_nothing_and_confirms_nothing() {
    let said = judge(&[HEARD, LOST], None, true);
    let blame = &said.judged.blame;
    assert_eq!(blame.no_verdict, BTreeSet::from([LOST]));
    assert!(blame.sites.is_empty() && blame.failures.is_empty() && blame.units.is_empty());
    assert!(said.judged.bindings.is_empty() && said.judged.refuted.keys.is_empty());
    assert!(said.judged.verdict.rejected.is_empty());
    let (yes, open) = (SiteAnswer::Confirmed, SiteAnswer::Unobserved);
    let answers = BTreeMap::from([(at(0), yes), (at(1), open), (at(2), open), (at(3), open)]);
    assert_eq!(said.slots, answers);
    assert_eq!(said.judged.unheard, BTreeSet::from([at(1), at(2), at(3)]));
    // The readers with a verdict do confirm the first three: the gate takes that back.
    assert_eq!(said.checked.sites, [yes, yes, yes, open]);
    assert!(!said.judged.clean() && !said.judged.publishes());
    assert_eq!(said.judged.but_for(), None);
    // The same image without that reader is as good as it gets.
    let alone = judge(&[HEARD], None, true);
    assert!(alone.judged.clean() && alone.judged.publishes(), "{:?}", alone.judged.verdict);
    assert_eq!(alone.slots, BTreeMap::from([(at(0), yes), (at(1), yes), (at(2), yes)]));
}

/// §1: without `--judged-control`, or if no reader has a verdict, nothing is attributed.
#[test]
fn wp1072_nothing_is_attributed_without_the_judged_control_or_without_any_verdict() {
    for (readers, judged) in [(&[HEARD, LOST][..], false), (&[LOST], true)] {
        let said = judge(readers, Some(1), judged);
        assert_eq!(said.judged.stop, Some("incomplete_verification"));
        assert_eq!(said.judged.blame.no_verdict, BTreeSet::from([LOST]));
        assert!(said.judged.blame.failures.is_empty() && said.judged.blame.sites.is_empty());
        assert!(said.slots.is_empty() && !said.judged.publishes());
    }
}

/// `spec/landed/migrate/WP-1128.md` §1: where the digest judges, a name that finds another
/// entity speaks against its readers alone, and not against the image, if the digest of EACH
/// reader that finds it is equal. It is refused all the same: only the end of the search,
/// which tells the name, accepts the reader.
#[test]
fn wp1128_a_refuted_name_is_of_its_readers_where_each_digest_is_equal() {
    use UnitVerdict::{Different, Equal, EqualInCore, Unknown};
    let only = (true, DigestUse::Only);
    let over = |of: &[(Digest, UnitVerdict)]| -> BTreeMap<Digest, Over> {
        of.iter().map(|&(id, unit)| (id, over(id, unit, None).unwrap())).collect()
    };
    // Verify has a finding against the reader, or accepts it.
    for finding in [true, false] {
        let against = Against { finding, ..FINDING };
        let said = |readers: &[Digest], how, over| {
            let said = judge_by(readers, Some(1), how, |_| against, over);
            let judged = said.judged;
            assert_eq!(said.slots[&at(1)], SiteAnswer::Refuted);
            assert_eq!(judged.bindings[&at(1)], readers.iter().copied().collect());
            assert!(!judged.clean() && !judged.publishes());
            let blamed = judged.blame.failures.get(&at(1)) == Some(&"binding");
            assert_eq!(blamed, judged.but_for().is_none(), "{:?}", judged.blame.failures);
            judged.but_for().cloned()
        };
        let both = BTreeSet::from([HEARD, ALSO]);
        let equal = || over(&[(HEARD, Equal), (ALSO, Equal)]);
        assert_eq!(said(&[HEARD], only, over(&[(HEARD, Equal)])), Some([HEARD].into()));
        assert_eq!(said(&[HEARD, ALSO], only, equal()), Some(both));
        for uses in [DigestUse::Off, DigestUse::First] {
            assert_eq!(said(&[HEARD, ALSO], (true, uses), equal()), None);
        }
        for unit in [Different, EqualInCore, Unknown] {
            assert_eq!(said(&[HEARD], only, over(&[(HEARD, unit)])), None, "{unit:?}");
            let one = over(&[(HEARD, Equal), (ALSO, unit)]);
            assert_eq!(said(&[HEARD, ALSO], only, one), None, "{unit:?}");
        }
        // One of them has no digest, or its compiler does not say what the digest says.
        assert_eq!(said(&[HEARD, ALSO], only, over(&[(HEARD, Equal)])), None);
        assert_eq!(said(&[HEARD], only, BTreeMap::new()), None);
        let mut disagrees = equal();
        disagrees.get_mut(&ALSO).unwrap().answer = Some(second::tests::said("other code"));
        assert_eq!(said(&[HEARD, ALSO], only, disagrees), None);
        // And no record says what one of them finds.
        let unfound = |id| Against { found: (id == HEARD).then_some(LOST), finding };
        let said = judge_by(&[HEARD, ALSO], Some(1), only, unfound, equal());
        assert!(said.judged.blame.failures.contains_key(&at(1)));
        assert_eq!(said.judged.but_for(), None);
    }
}
