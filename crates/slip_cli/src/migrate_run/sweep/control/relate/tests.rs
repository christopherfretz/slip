//! WP-821. What each source of a relation gives, and in which order.
use super::super::holds::Place;
use super::*;
use crate::migrate_run::blame::Survey;
use crate::migrate_run::judge::tests::with_basis;
use crate::migrate_run::judge_sites::tests::mismatching_reader;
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
#[derive(Clone, Copy)]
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

/// The shard of a reader for which the transform failed.
fn failed(round: u64) -> Shard {
    let mut shard = shard(round, &[]);
    let edits = shard.edits.as_mut().unwrap();
    edits.files.clear();
    edits.changed.clear();
    edits.renamed.clear();
    edits.instances.clear();
    edits.failure = Some(slip_model::edits::Failure {
        kind: slip_model::edits::FailureKind::StepBudget,
        message: "too many steps".into(),
        place: None,
        rendered: String::new(),
        refusal: None,
    });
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

/// What the store has at the place of the plan of [`READER`].
enum Plan<'a> {
    Of(&'a [Said]),
    /// The run of the transform failed.
    Failed,
    Cut,
    /// This shard, whoever it is of.
    Other(&'a dyn Fn(u64) -> Shard),
    /// Something that is no file.
    NoFile,
    None,
}

fn related(plan: &Plan<'_>, survey: &Survey, table: &Physical, about: About) -> Relation {
    with_basis("wp821-relate", |basis| {
        let publish = |shard: &Shard| {
            let (id, bytes) = (&basis.plan_id, shard.to_bytes());
            basis.store.publish_shard(id, Phase::Map, basis.round, &READER, &bytes).unwrap();
            bytes
        };
        let path = basis.store.shard_path(&basis.plan_id, Phase::Map, basis.round, &READER);
        let put = |bytes: &[u8]| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
        };
        let one = [Said(10, 20, Stance::Replace, tiers::T0, &[FOUND])];
        match plan {
            Plan::Of(said) => _ = publish(&shard(basis.round, said)),
            Plan::Failed => _ = publish(&failed(basis.round)),
            Plan::Cut => {
                let bytes = shard(basis.round, &one).to_bytes();
                put(&bytes[..bytes.len() / 2]);
            }
            Plan::Other(shard) => put(&shard(basis.round).to_bytes()),
            Plan::NoFile => std::fs::create_dir_all(&path).unwrap(),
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

/// An error is not the same as no claims: no lookup stands beside a plan that is
/// lost. What the row names does not come from the plan, so it does.
#[test]
fn wp821_a_plan_that_cannot_be_read_leaves_the_rows_unknown() {
    let table = lookups(12, &[(UnitRef::Keyed(FOUND), None)]);
    let survey = Survey::with_members(FILE, &[(0, 50, AROUND)]);
    for named in [None, Some(FOUND)] {
        let r = related(&Plan::Cut, &survey, &table, About { named, ..places(&[12]) });
        assert_eq!((r.found, r.via, r.from), unknown());
        assert_eq!(r.names, named.into_iter().collect());
        assert_eq!(r.flags, Flags { unreadable: true, ..Flags::default() });
        assert_eq!(r.context, only(AROUND));
    }
    // Without a plan the lookups of the survey still stand.
    let r = related(&Plan::None, &survey, &table, places(&[12]));
    assert_eq!((r.found, r.via, r.from), (only(FOUND), Via::Ordinary, Some((0, "lookup"))));
    assert_eq!(r.flags, Flags { no_plan: true, ..Flags::default() });
}

/// The store cannot give the shard. That is an error, and not a reader without
/// a plan.
#[test]
fn wp821_a_plan_that_the_store_cannot_give_is_unreadable() {
    let table = lookups(12, &[(UnitRef::Keyed(FOUND), None)]);
    let r = related(&Plan::NoFile, &Survey::default(), &table, places(&[12]));
    assert_eq!((r.found, r.via, r.from), unknown());
    assert_eq!(r.flags, Flags { unreadable: true, ..Flags::default() });
}

/// A failed run has no claims because it has no plan. The lookups still answer.
#[test]
fn wp821_a_failed_plan_is_no_plan() {
    let table = lookups(12, &[(UnitRef::Keyed(FOUND), None)]);
    let r = related(&Plan::Failed, &Survey::default(), &table, places(&[12]));
    assert_eq!((r.found, r.via, r.from), (only(FOUND), Via::Ordinary, Some((0, "lookup"))));
    assert_eq!(r.flags, Flags { no_plan: true, ..Flags::default() });
}

/// `other` is at the place of the reader's plan, and none of it is used.
fn is_not_the_plan(other: &dyn Fn(u64) -> Shard) {
    let table = lookups(12, &[(UnitRef::Keyed(FOUND), None)]);
    let r = related(&Plan::Other(other), &Survey::default(), &table, places(&[12]));
    assert_eq!((r.found, r.via, r.from), unknown());
    assert_eq!(r.flags, Flags { unreadable: true, ..Flags::default() });
}

const STAYING: [Said; 1] = [Said(10, 20, Stance::Replace, tiers::T0, &[STAYS])];

#[test]
fn wp821_a_swapped_shard_is_not_this_readers_claims() {
    is_not_the_plan(&|round| Shard { observer: Digest([9; 32]), ..shard(round, &STAYING) });
}

#[test]
fn wp821_a_shard_of_another_round_is_not_this_plans_claims() {
    is_not_the_plan(&|round| shard(round + 7, &STAYING));
}

/// It has no claims, which is not the same as a reader without a plan.
#[test]
fn wp821_a_shard_of_verify_is_not_a_plan() {
    is_not_the_plan(&|round| {
        let (_, shard) =
            mismatching_reader(READER, vec![finding(Mark::default(), Mark::default())]);
        Shard { round, ..shard }
    });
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
    // One of no entity does not hide the one around it.
    let empty = [nested[0], Said(12, 20, Stance::Refuse, tiers::T0, &[])];
    assert_eq!(got(&empty, &none, places(&[12])), claim());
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

/// The claims and the lookups of each place in turn. What the row names is no
/// source, and hides none.
#[test]
fn wp821_the_first_source_answers() {
    let table = lookups(12, &[(UnitRef::Keyed(STAYS), None)]);
    let plan =
        [Said(12, 13, Stance::Refuse, 1, &[FOUND]), Said(30, 31, Stance::Refuse, 1, &[FOUND])];
    let named = About { named: Some(AROUND), ..places(&[12]) };
    let r = related(&Plan::Of(&plan), &Survey::default(), &table, named.clone());
    assert_eq!((r.names, r.found), (only(AROUND), only(FOUND)));
    assert_eq!((r.via, r.from), (Via::Ordinary, Some((0, "claim"))));
    let r = related(&Plan::Of(&[]), &Survey::default(), &Physical::default(), named);
    assert_eq!((r.names, (r.found, r.via, r.from)), (only(AROUND), unknown()));
    assert_eq!(got(&plan, &table, places(&[12])).2, Some((0, "claim")));
    assert_eq!(got(&plan, &table, places(&[5, 30, 12])).2, Some((1, "claim")));
    // The lookup at the first place is before a claim at the second.
    assert_eq!(got(&plan[1..], &table, places(&[12, 30])).2, Some((0, "lookup")));
}

/// WP-821 §3. A claim or a lookup at an instantiation frame is of the call that
/// reached the template, and not of the place. The frame still gives the context.
#[test]
fn wp821_a_frame_gives_the_context_and_no_answer() {
    let survey = Survey::with_members(FILE, &[(10, 20, AROUND)]);
    let table = lookups(14, &[(UnitRef::Keyed(FOUND), None)]);
    let plan =
        [Said(12, 13, Stance::Refuse, 1, &[FOUND]), Said(30, 31, Stance::Refuse, 1, &[STAYS])];
    let ask = |spots: &[(u64, &'static str)]| {
        let places = spots.iter().map(|&(offset, mark)| Spot { mark, ..spot(offset) }).collect();
        related(&Plan::Of(&plan), &survey, &table, About { named: None, places })
    };
    for (at, record) in [(12, "claim"), (14, "lookup")] {
        // The same place answers if it is not a frame.
        let r = ask(&[(5, "subject"), (at, "caret")]);
        assert_eq!((r.found, r.from), (only(FOUND), Some((1, record))));
        let r = ask(&[(5, "subject"), (at, FRAME)]);
        assert_eq!((r.found, r.via, r.from), unknown(), "{record}");
        assert_eq!(r.context, only(AROUND), "{record}");
        assert_eq!(r.at.len(), 2);
        // Nor does it hide a place after it, which keeps its number.
        let r = ask(&[(5, "subject"), (at, FRAME), (30, "expansion")]);
        assert_eq!((r.found, r.from), (only(STAYS), Some((2, "claim"))));
    }
}

/// The first place that has a mover around it gives the context.
#[test]
fn wp821_the_context_is_of_the_first_place_that_has_any() {
    let survey = Survey::with_members(FILE, &[(10, 20, AROUND), (30, 40, FOUND)]);
    let context = |offsets: &[u64]| {
        related(&Plan::Of(&[]), &survey, &Physical::default(), places(offsets)).context
    };
    assert_eq!(context(&[5, 12, 32]), only(AROUND));
    assert_eq!(context(&[32, 12]), only(FOUND));
    assert_eq!(context(&[5]), BTreeSet::new());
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

fn finding(pre: Mark, post: Mark) -> Finding {
    Finding {
        kind: FindingKind::Changed,
        key: Some(FOUND),
        file: vec![],
        pre: None,
        post: None,
        name: String::new(),
        location: Some(Where { pre, post }),
    }
}

#[test]
fn wp821_a_finding_has_the_place_before_the_edits_first() {
    let mark = |offset, spelled, buffer| Mark {
        file: FILE.to_vec(),
        source: Some(SourcePoint { directive: None, offset, spelled, buffer }),
        ..Mark::default()
    };
    let about = |f: &Finding, movers| About::finding(f, &Survey::default(), &image(), &movers);
    let f = finding(mark(30, Some(20), text(1)), mark(50, None, text(2)));
    let all = about(&f, only(FOUND));
    assert_eq!(marks(&all), [(20, "pre_token"), (30, "pre"), (52, "post")]);
    assert_eq!(all.named, Some(FOUND));
    // A mark that was read back from a shard has a line and no offset.
    let line = |file: &[u8]| Mark { file: file.to_vec(), line: 3, ..Mark::default() };
    let read_back = about(&finding(line(FILE), line(FILE)), only(FOUND));
    assert_eq!((marks(&read_back), read_back.named), (vec![], Some(FOUND)));
    // A unit that stays is not named.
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

fn nothing(at: Vec<Spot>) -> Relation {
    Relation {
        row: RowId::bare(READER, "finding"),
        at,
        names: BTreeSet::new(),
        from: None,
        found: BTreeSet::new(),
        via: Via::Unknown,
        context: BTreeSet::new(),
        flags: Flags::default(),
    }
}

/// The report of the plan with the number 7.
fn reported(relations: &[Relation], movers: &BTreeSet<Digest>) -> Value {
    with_basis("wp821-report", |basis| {
        let basis = Basis { round: 7, ..*basis };
        report(relations, &basis, &Physical::default(), movers)
    })
}

fn listed(report: &Value) -> &[Value] {
    report.get("rows").and_then(Value::as_array).unwrap()
}

#[test]
fn wp821_the_report_says_each_thing_of_a_row_by_its_name() {
    let spots = [(3, "subject"), (12, "frame")];
    let at = spots.map(|(offset, mark)| Spot { mark, ..spot(offset) }).to_vec();
    let one = Relation {
        names: only(AROUND),
        from: Some((1, "lookup")),
        found: only(FOUND),
        via: Via::Adl { bringers: only(BRINGER) },
        context: only(STAYS),
        ..nothing(at)
    };
    let all = reported(std::slice::from_ref(&one), &only(FOUND));
    assert_eq!(all.get("plan").and_then(Value::as_u64), Some(7));
    assert_eq!(all.get("naming").and_then(Value::as_u64), Some(1));
    let [row] = listed(&all) else { panic!("{all:?}") };
    let entity = |key: Digest, moves| {
        Value::Array(vec![json_obj(vec![
            ("name", Value::Null),
            ("key", Value::Str(key.to_string())),
            ("moves", Value::Bool(moves)),
        ])])
    };
    for (field, want) in [
        ("names", entity(AROUND, false)),
        ("found", entity(FOUND, true)),
        ("bringers", entity(BRINGER, false)),
        ("context", entity(STAYS, false)),
        ("via", Value::Str("adl".into())),
        ("record", Value::Str("lookup".into())),
        ("place", json_u64(1)),
    ] {
        assert_eq!(row.get(field), Some(&want), "{field}");
    }
    let places = row.get("places").and_then(Value::as_array).unwrap();
    let marks: Vec<_> = places.iter().map(|at| at.get("mark").unwrap().as_str()).collect();
    assert_eq!(marks, [Some("subject"), Some("frame")]);
    // Each flag alone, so that none is said for another.
    let flags = ["unreadable", "no_plan", "uses_joined"];
    for (i, flag) in flags.iter().enumerate() {
        let [unreadable, no_plan, uses_joined] = [0, 1, 2].map(|n| n == i);
        let flags_of = Flags { unreadable, no_plan, uses_joined };
        let all = reported(&[Relation { flags: flags_of, ..one.clone() }], &only(FOUND));
        let row = &listed(&all)[0];
        let set: Vec<_> = flags.iter().filter(|f| row.get(f) == Some(&Value::Bool(true))).collect();
        assert_eq!(set, [flag]);
    }
}

/// The digest of an entity of one file changes with the directory of the tree.
/// Here it would put the rows the other way round.
#[test]
fn wp821_the_order_of_the_rows_does_not_use_the_digests() {
    let [low, high] = [FOUND, STAYS];
    let of = |key| Relation { found: only(key), ..nothing(vec![spot(3)]) };
    let all = reported(&[of(low), of(high)], &only(low));
    let moves = |row: &Value| {
        let found = row.get("found").and_then(Value::as_array).unwrap();
        found[0].get("moves") == Some(&Value::Bool(true))
    };
    assert_eq!(listed(&all).iter().map(moves).collect::<Vec<_>>(), [false, true]);
}

/// The totals are of all rows, the list has 200. Its order is that of the
/// places, whatever order the rows come in.
#[test]
fn wp821_the_report_has_at_most_200_rows_of_a_plan() {
    let relation = |lo| Relation {
        row: RowId { place: Some(Place::At(FILE.to_vec(), lo)), ..RowId::bare(READER, "finding") },
        names: if lo < 5 { only(AROUND) } else { BTreeSet::new() },
        via: if lo < 3 { Via::Ordinary } else { Via::Unknown },
        ..nothing(vec![spot(lo)])
    };
    let of = |lows: &mut dyn Iterator<Item = u64>| {
        let rows: Vec<_> = lows.map(relation).collect();
        reported(&rows, &BTreeSet::new())
    };
    let one = of(&mut (0..203));
    assert_eq!(one, of(&mut (0..203).rev()));
    let number = |v: &Value, key| v.get(key).and_then(Value::as_u64);
    let rows = listed(&one);
    assert_eq!((rows.len(), number(&one, "omitted")), (200, Some(3)));
    let last = rows[199].get("places").and_then(Value::as_array).unwrap();
    assert_eq!(number(&last[0], "offset"), Some(199));
    let totals = one.get("totals").unwrap();
    let totals = VIAS.map(|via| number(totals, via).unwrap());
    assert_eq!(totals, [3, 0, 200]);
    assert_eq!(number(&one, "naming"), Some(5));
    assert_eq!(number(&of(&mut (0..200)), "omitted"), Some(0));
}
