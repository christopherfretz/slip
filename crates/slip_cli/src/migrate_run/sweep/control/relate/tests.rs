//! WP-821. What each source of a relation gives, and in which order.
use super::super::holds::Place;
use super::*;
use crate::migrate_run::blame::Survey;
use crate::migrate_run::judge::tests::with_basis;
use crate::verify_diagnostics::Site as At;
use slip_model::FileRef;
use slip_model::migrate::HoldRoute;
use slip_model::overlay::{OverlayFile, OverlaySpan};
use slip_model::verdict::{FindingKind, Site as Mark, SourcePoint, Where};

const READER: Digest = Digest([1; 32]);
const FOUND: Digest = Digest([2; 32]);
const STAYS: Digest = Digest([3; 32]);
const AROUND: Digest = Digest([4; 32]);
const BRINGER: Digest = Digest([5; 32]);
const FILE: &[u8] = b"/a.h";

fn spot(offset: u64) -> Spot {
    Spot { path: FILE.to_vec(), offset, mark: "caret" }
}

fn places(offsets: &[u64]) -> About {
    About { named: None, places: offsets.iter().map(|&lo| spot(lo)).collect() }
}

/// A claim of the reader's plan over `lo..hi` of [`FILE`].
struct Said(u64, u64, Stance, u64, &'static [Digest]);

fn shard(round: u64, said: &[Said]) -> Shard {
    let raw = include_bytes!("../../../../../../slip_model/tests/golden/shard-edits.json");
    let mut shard = Shard::from_json(&slip_model::json::parse(raw).unwrap()).unwrap();
    (shard.observer, shard.round) = (READER, round);
    let edits = shard.edits.as_mut().unwrap();
    edits.files[0].path = FILE.to_vec();
    let golden = |stance| {
        let claim = edits.claims.iter().find(|c| c.stance == stance);
        let mut claim = claim.expect("the golden shard has each stance").clone();
        claim.pieces.truncate(1);
        claim
    };
    let claims = said.iter().map(|&Said(lo, hi, stance, tiers, subjects)| {
        let macro_site = (tiers != tiers::T0)
            .then(|| slip_model::edits::MacroSite { name_start: lo, name: b"M".to_vec() });
        let subjects = subjects.to_vec();
        slip_model::edits::Claim { file: 0, lo, hi, tiers, subjects, macro_site, ..golden(stance) }
    });
    let claims: Vec<_> = claims.collect();
    edits.subjects = said
        .iter()
        .flat_map(|said| said.4)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|&id| slip_model::edits::Subject { id, ..edits.subjects[0].clone() })
        .collect();
    edits.files.truncate(1);
    (edits.links, edits.groups, edits.reports) = (vec![], vec![], vec![]);
    edits.claims = claims;
    shard
}

/// The lookups at one place: what each route found and who brought it.
fn lookups(at: u64, routes: &[(UnitRef, Option<UnitRef>)]) -> Physical {
    let row = |&(found, by): &(UnitRef, Option<UnitRef>)| HoldRow {
        class: slip_model::migrate::HoldClass::HRo,
        site: at,
        holder: None,
        routes: vec![HoldRoute {
            found,
            kind: by.map_or(RouteKind::OrdNs, |by| RouteKind::AdlNs { bringers: vec![by] }),
        }],
    };
    let rows = routes.iter().map(row).collect();
    let lookups = BTreeMap::from([(FILE.to_vec(), BTreeMap::from([(at, rows)]))]);
    let mut table = Physical::default();
    table.lookups = lookups;
    table
}

/// What the plan of [`READER`] is in the store.
enum Plan<'a> {
    Of(&'a [Said]),
    Cut,
    None,
}

fn related(plan: &Plan<'_>, survey: &Survey, table: &Physical, about: About) -> Relation {
    with_basis("wp821-relate", |basis| {
        let publish = |said: &[Said]| {
            let (id, bytes) = (&basis.plan_id, shard(basis.round, said).to_bytes());
            basis.store.publish_shard(id, Phase::Map, basis.round, &READER, &bytes).unwrap();
            bytes
        };
        match plan {
            Plan::Of(said) => _ = publish(said),
            Plan::Cut => {
                let bytes = publish(&[Said(10, 20, Stance::Replace, tiers::T0, &[FOUND])]);
                let path = basis.store.shard_path(&basis.plan_id, Phase::Map, basis.round, &READER);
                std::fs::remove_file(&path).unwrap();
                std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
            }
            Plan::None => {}
        }
        let rows = vec![(RowId::bare(READER, "diagnostic"), about)];
        let readers = [(READER, rows)].into_iter();
        let mut all = relate(readers, survey, table, basis, &BTreeSet::from([FOUND, AROUND]));
        assert_eq!(all.len(), 1);
        all.remove(0)
    })
}

type Got = (BTreeSet<Digest>, Via, Option<(usize, &'static str)>);

fn got(plan: &[Said], table: &Physical, about: About) -> Got {
    let r = related(&Plan::Of(plan), &Survey::default(), table, about);
    assert_eq!((r.flags.unreadable, r.flags.no_plan), (false, false));
    (r.found, r.via, r.from)
}

fn only(key: Digest) -> BTreeSet<Digest> {
    BTreeSet::from([key])
}

fn unknown() -> Got {
    (BTreeSet::new(), Via::Unknown, None)
}

/// An error is not the same as no claims: neither the name nor a lookup of the row stands beside a plan that is lost.
#[test]
fn wp821_a_plan_that_cannot_be_read_leaves_the_rows_unknown() {
    let table = lookups(12, &[(UnitRef::Keyed(FOUND), None)]);
    let survey = Survey::with_members(FILE, &[(0, 50, AROUND)]);
    for named in [None, Some(FOUND)] {
        let r = related(&Plan::Cut, &survey, &table, About { named, ..places(&[12]) });
        assert_eq!((r.found, r.via, r.from), unknown());
        assert_eq!(r.flags, Flags { unreadable: true, ..Flags::default() });
        assert_eq!(r.context, only(AROUND));
    }
    // Without a plan the lookups of the survey still stand.
    let r = related(&Plan::None, &survey, &table, places(&[12]));
    assert_eq!((r.found, r.via, r.from), (only(FOUND), Via::Ordinary, Some((0, "lookup"))));
    assert_eq!(r.flags, Flags { no_plan: true, ..Flags::default() });
}

/// A claim refers from its first byte to the one before its end, written or
/// refused. One that keeps its text says nothing, nor does one of no entity.
#[test]
fn wp821_a_claim_answers_for_the_places_in_it() {
    let none = Physical::default();
    let claim = || (only(FOUND), Via::Ordinary, Some((0, "claim")));
    for stance in [Stance::Replace, Stance::Refuse] {
        let plan = [Said(10, 20, stance, tiers::T0, &[FOUND])];
        for (at, want) in [(9, unknown()), (10, claim()), (19, claim()), (20, unknown())] {
            assert_eq!(got(&plan, &none, places(&[at])), want, "{at}");
        }
    }
    let keep = [Said(10, 20, Stance::Keep, tiers::T0, &[FOUND])];
    assert_eq!(got(&keep, &none, places(&[12])), unknown());
    assert_eq!(got(&[Said(10, 20, Stance::Refuse, 1, &[])], &none, places(&[12])), unknown());
    // The inner one of two, and an entity that stays all the same.
    let nested = [
        Said(10, 40, Stance::Refuse, tiers::T0, &[FOUND]),
        Said(12, 20, Stance::Refuse, tiers::T0, &[STAYS]),
    ];
    assert_eq!(got(&nested, &none, places(&[12])).0, only(STAYS));
    assert_eq!(got(&nested, &none, places(&[30])).0, only(FOUND));
}

/// The name of an opening has the units that it declares for subjects.
#[test]
fn wp821_an_opening_refers_to_nothing() {
    let plan = [Said(10, 16, Stance::Replace, tiers::T0, &[FOUND])];
    let mut survey = Survey::with_members(FILE, &[(10, 90, AROUND)]);
    survey.openings.insert(super::super::site(FILE, 10, 16));
    let r = related(&Plan::Of(&plan), &survey, &Physical::default(), places(&[10]));
    assert_eq!((r.found, r.via, r.from), unknown());
    assert_eq!(r.context, only(AROUND));
    // The same in a macro body, where the table has it.
    let mut table = Physical::default();
    let mut body = slip_reduce::fold::Body::default();
    body.subjects = only(FOUND);
    table.bodies.sites.insert(Range { path: FILE.to_vec(), lo: 10, hi: 16 }, body);
    let plan = [Said(10, 16, Stance::Refuse, tiers::T2, &[FOUND])];
    assert_eq!(got(&plan, &table, places(&[10])), unknown());
}

#[test]
fn wp821_only_a_macro_body_joins_its_uses() {
    let joined = |tier, subjects| {
        let plan = [Said(10, 16, Stance::Refuse, tier, subjects)];
        let (survey, table) = (Survey::default(), Physical::default());
        related(&Plan::Of(&plan), &survey, &table, places(&[10])).flags.uses_joined
    };
    assert!(joined(tiers::T2, &[FOUND, STAYS]));
    assert!(!joined(tiers::T2, &[FOUND]));
    assert!(!joined(tiers::T1, &[FOUND, STAYS]));
}

/// Every lookup at the place counts. One entity that an argument brought is
/// enough for `Adl`; one outside of the program is none.
#[test]
fn wp821_all_lookups_at_the_place_count() {
    let key = UnitRef::Keyed;
    let look = |routes: &[_], at| got(&[], &lookups(12, routes), places(&[at]));
    let from = Some((0, "lookup"));
    let both = BTreeSet::from([FOUND, STAYS]);
    let adl = Via::Adl { bringers: only(BRINGER) };
    let argument = (key(FOUND), Some(key(BRINGER)));
    assert_eq!(look(&[argument, (key(STAYS), None)], 12), (both.clone(), adl.clone(), from));
    assert_eq!(look(&[(key(FOUND), None), (key(STAYS), None)], 12), (both, Via::Ordinary, from));
    assert_eq!(look(&[argument, (UnitRef::Fixed, Some(key(STAYS)))], 12).1, adl);
    let nobody = Via::Adl { bringers: BTreeSet::new() };
    assert_eq!(look(&[(key(FOUND), Some(UnitRef::Fixed))], 12), (only(FOUND), nobody, from));
    assert_eq!(look(&[(UnitRef::Fixed, None), (UnitRef::Pinned, None)], 12), unknown());
    // Exactly at the place.
    assert_eq!(look(&[argument], 11), unknown());
    assert_eq!(look(&[argument], 13), unknown());
}

/// The row's own name, then the claims and the lookups of each place in turn.
#[test]
fn wp821_the_first_source_answers() {
    let table = lookups(12, &[(UnitRef::Keyed(STAYS), None)]);
    let plan =
        [Said(12, 13, Stance::Refuse, 1, &[FOUND]), Said(30, 31, Stance::Refuse, 1, &[FOUND])];
    let named = About { named: Some(AROUND), ..places(&[12]) };
    assert_eq!(got(&plan, &table, named), (only(AROUND), Via::Named, None));
    assert_eq!(got(&plan, &table, places(&[12])).2, Some((0, "claim")));
    assert_eq!(got(&plan, &table, places(&[5, 30, 12])).2, Some((1, "claim")));
    // The lookup at the first place is before a claim at the second.
    assert_eq!(got(&plan[1..], &table, places(&[12, 30])).2, Some((0, "lookup")));
}

/// A key inside of a unit is given as that unit, wherever it is recorded.
#[test]
fn wp821_an_entity_is_given_as_its_unit() {
    let survey = Survey::with_units(&[(STAYS, FOUND)]);
    let plan = [Said(10, 20, Stance::Refuse, 1, &[STAYS])];
    let table = lookups(30, &[(UnitRef::Keyed(STAYS), Some(UnitRef::Keyed(STAYS)))]);
    for at in [10, 30] {
        let r = related(&Plan::Of(&plan), &survey, &table, places(&[at]));
        assert_eq!(r.found, only(FOUND), "{at}");
    }
}

fn text(byte: u8) -> Content {
    Content { size: 100, content: Digest([byte; 32]) }
}

/// `/a.h` is written at 10 and has two bytes less after that.
fn image() -> Overlay {
    let span = OverlaySpan { pre_lo: 10, pre_hi: 16, post_lo: 10, post_hi: 14 };
    let file = OverlayFile { path: FILE.to_vec(), pre: text(1), post: text(2), spans: vec![span] };
    Overlay {
        edits: Digest([0; 32]),
        files: vec![file],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    }
}

fn marks(about: &About) -> Vec<(u64, &'static str)> {
    about.places.iter().map(|at| (at.offset, at.mark)).collect()
}

/// Whatever order the front end gives. A file that is not that of the image
/// has no place, and a place is asked once.
#[test]
fn wp821_the_places_of_an_error_are_asked_in_order() {
    let at = |lo, kind, read: Content| At {
        file: FileRef { path: FILE.to_vec(), size: read.size, content: read.content },
        lo,
        hi: lo + 1,
        kind,
    };
    let sites = [
        (70, Kind::Expansion),
        (60, Kind::Frame),
        (50, Kind::Note),
        (50, Kind::Range),
        (50, Kind::Declaration),
        (40, Kind::Caret),
        (12, Kind::Subject),
        (40, Kind::Subject),
    ];
    let mut sites: Vec<_> = sites.map(|(lo, kind)| at(lo, kind, text(2))).into();
    sites.push(at(80, Kind::Subject, text(1)));
    let d = Diagnostic { message: String::new(), sites };
    let about = About::error(&d, Some(FOUND), &Survey::default(), &image());
    let want = [(10, "subject"), (42, "subject"), (62, "frame"), (72, "expansion")];
    assert_eq!((marks(&about), about.named), (want.to_vec(), Some(FOUND)));
}

#[test]
fn wp821_a_finding_has_the_place_before_the_edits_first() {
    let mark = |offset, spelled, buffer| Mark {
        file: FILE.to_vec(),
        source: Some(SourcePoint { directive: None, offset, spelled, buffer }),
        ..Mark::default()
    };
    let finding = |pre, post| Finding {
        kind: FindingKind::Changed,
        key: Some(FOUND),
        file: vec![],
        pre: None,
        post: None,
        name: String::new(),
        location: Some(Where { pre, post }),
    };
    let about = |f: &Finding, movers| About::finding(f, &Survey::default(), &image(), &movers);
    let f = finding(mark(30, Some(20), text(1)), mark(50, None, text(2)));
    let all = about(&f, only(FOUND));
    assert_eq!(marks(&all), [(20, "pre_token"), (30, "pre"), (52, "post")]);
    assert_eq!(all.named, Some(FOUND));
    // A unit that stays is not what the row is about.
    assert_eq!(about(&f, only(STAYS)).named, None);
    let other = finding(mark(30, None, text(2)), mark(50, None, text(1)));
    assert_eq!(marks(&about(&other, only(FOUND))), []);
}

#[test]
fn wp821_a_slot_names_its_only_mover() {
    let at = super::super::site(FILE, 10, 16);
    let movers = BTreeSet::from([FOUND, AROUND]);
    let slot =
        |subjects: &[Digest]| About::slot(&at, &subjects.iter().copied().collect(), &movers).named;
    assert_eq!(slot(&[FOUND, STAYS]), Some(FOUND));
    assert_eq!((slot(&[FOUND, AROUND]), slot(&[STAYS])), (None, None));
    assert_eq!(marks(&About::slot(&at, &movers, &movers)), [(10, "slot")]);
}

/// The totals are of all rows, the list has 200. Its order is that of the
/// places, whatever order the rows come in.
#[test]
fn wp821_the_report_has_at_most_200_rows_of_a_plan() {
    let relation = |lo| Relation {
        row: RowId { place: Some(Place::At(FILE.to_vec(), lo)), ..RowId::bare(READER, "finding") },
        at: vec![spot(lo)],
        from: None,
        found: BTreeSet::new(),
        via: if lo < 3 { Via::Ordinary } else { Via::Unknown },
        context: BTreeSet::new(),
        flags: Flags::default(),
    };
    let of = |lows: &mut dyn Iterator<Item = u64>| {
        let rows: Vec<_> = lows.map(relation).collect();
        with_basis("wp821-report", |basis| {
            report(&rows, basis, &Physical::default(), &BTreeSet::new())
        })
    };
    let one = of(&mut (0..203));
    assert_eq!(one, of(&mut (0..203).rev()));
    let number = |v: &Value, key| v.get(key).and_then(Value::as_u64);
    let rows = one.get("rows").and_then(Value::as_array).unwrap();
    assert_eq!((rows.len(), number(&one, "omitted")), (200, Some(3)));
    let last = rows[199].get("places").and_then(Value::as_array).unwrap();
    assert_eq!(number(&last[0], "offset"), Some(199));
    let totals = one.get("totals").unwrap();
    let totals = VIAS.map(|via| number(totals, via).unwrap());
    assert_eq!(totals, [0, 3, 0, 200]);
    assert_eq!(number(&of(&mut (0..200)), "omitted"), Some(0));
}

#[path = "zz_review.rs"]
mod zz_review;
