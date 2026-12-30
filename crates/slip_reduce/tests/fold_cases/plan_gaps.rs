//! WP-992 (`spec/landed/migrate/WP-992.md` §1): with `list_plan_gaps` the fold goes on
//! past a unit that it cannot place, and says so. Without it each of these fails.
use super::*;
use slip_model::refused_unit;
use slip_reduce::fold::{PlanGap, PlanGapKind};

const KNOWN: Digest = Digest([1; 32]);
const GHOST: Digest = Digest([2; 32]);
const SAID: &str = "unit_unknown: unit legacy::Y under --from is declared in owned file /src/b.cpp";

fn options(list: bool) -> FoldOptions {
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.list_plan_gaps = list;
    opts
}

/// A fold over one reader of `/src/a.h` with these facts.
fn fold_rows(mut rows: Vec<FactRow>, opts: &mut FoldOptions) -> Result<FoldOutput, FoldError> {
    rows.sort_by_key(|row| row.kind);
    let mut store = BTreeMap::new();
    let blob = put_blob(&mut store, &FactBlob::new(b"/src/a.h".to_vec(), rows));
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob])))] };
    fold(&shards, &store, &NoFiles, opts)
}

fn declares(keys: &[Digest]) -> FactRow {
    let fact = DefinedFact {
        defined: Vec::new(),
        declared_only: keys.to_vec(),
        declared_only_members: Vec::new(),
    };
    fact.into_row()
}

fn owns(keys: &[(Digest, &str)]) -> FactRow {
    let entities = keys.iter().map(|&(key, name)| owned(key, KeyKind::Class, name, false));
    OwnershipFact { entities: entities.collect(), local: Vec::new() }.into_row()
}

/// The words are those with which the fold would end.
fn gap(kind: PlanGapKind, name: Option<&str>, error: &FoldError) -> PlanGap {
    let file = Some(b"/src/a.h".to_vec());
    PlanGap {
        kind,
        what: GHOST,
        name: name.map(Into::into),
        file,
        words: error.to_string(),
        place: None,
    }
}

#[test]
fn wp992_a_stayer_in_no_members_fact_is_left_out_of_the_kept_export() {
    let rows = || vec![declares(&[GHOST]), members_row(&[KNOWN])];
    let error = fold_rows(rows(), &mut options(false)).unwrap_err();
    assert_eq!(error, FoldError::UnitUnknown { key: GHOST, name: None });
    let out = fold_rows(rows(), &mut options(true)).unwrap();
    assert_eq!(out.plan_gaps, [gap(PlanGapKind::Stayer, None, &error)]);
    assert!(out.stay_set.get(&GHOST).is_some());
    assert!(!out.stay_set.kept.contains(&GHOST));
}

#[test]
fn wp992_a_mover_in_no_members_fact_stays_and_the_others_move() {
    let rows = || vec![owns(&[(KNOWN, "legacy::K"), (GHOST, "legacy::Y")]), members_row(&[KNOWN])];
    let error = fold_rows(rows(), &mut options(false)).unwrap_err();
    assert_eq!(error, FoldError::MoverUnknown { key: GHOST, name: Some("legacy::Y".into()) });
    let out = fold_rows(rows(), &mut options(true)).unwrap();
    assert_eq!(out.plan_gaps, [gap(PlanGapKind::Mover, Some("legacy::Y"), &error)]);
    assert_eq!((&out.mover_units[..], &out.stayer_units[..]), (&[KNOWN][..], &[GHOST][..]));
    assert!(!out.stay_set.kept.contains(&GHOST));
}

/// A line of the policy keeps such a unit, and then the words are those of a unit that stays.
#[test]
fn wp992_a_unit_that_a_policy_keeps_has_the_words_of_a_stayer() {
    let rows = || vec![owns(&[(KNOWN, "legacy::K"), (GHOST, "legacy::Y")]), members_row(&[KNOWN])];
    let [mut without, mut with] = [false, true].map(options);
    for opts in [&mut without, &mut with] {
        opts.policy = Policy::parse("stay legacy::Y").unwrap();
    }
    let error = fold_rows(rows(), &mut without).unwrap_err();
    assert_eq!(error, FoldError::UnitUnknown { key: GHOST, name: Some("legacy::Y".into()) });
    let out = fold_rows(rows(), &mut with).unwrap();
    assert_eq!(out.plan_gaps, [gap(PlanGapKind::Stayer, Some("legacy::Y"), &error)]);
}

/// What is tied to such a mover stays with it, as with every unit that stays.
#[test]
fn wp992_what_is_tied_to_an_unplaced_mover_stays_with_it() {
    let link = PrimaryLink { dependent: KNOWN, primary: GHOST };
    let rows = vec![
        owns(&[(KNOWN, "legacy::K"), (GHOST, "legacy::Y")]),
        members_row(&[KNOWN]),
        PrimariesFact { links: vec![link] }.into_row(),
    ];
    let out = fold_rows(rows, &mut options(true)).unwrap();
    assert_eq!(out.stay_set.get(&KNOWN), Some(&[StayReason::S7Primary][..]));
    assert_eq!(out.stay_set.kept, [KNOWN]);
    assert_eq!(out.plan_gaps.len(), 1);
}

/// A row that says what a lookup finds can name one, too. The fold ends at the row, before
/// it asks what moves, so the words are those of a unit that stays.
#[test]
fn wp992_an_unplaced_unit_that_a_lookup_finds_is_listed() {
    let hold = HoldRow {
        class: HoldClass::HOp,
        site: 5,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(KNOWN), vec![UnitRef::Keyed(GHOST)])],
    };
    let rows = || {
        vec![owns(&[(KNOWN, "legacy::K")]), members_row(&[KNOWN]), holds_row(vec![hold.clone()])]
    };
    let error = fold_rows(rows(), &mut options(false)).unwrap_err();
    assert_eq!(error, FoldError::UnitUnknown { key: GHOST, name: None });
    let out = fold_rows(rows(), &mut options(true)).unwrap();
    let [gap] = &out.plan_gaps[..] else { panic!("{:?}", out.plan_gaps) };
    assert_eq!((gap.kind, gap.what), (PlanGapKind::Stayer, GHOST));
    assert_eq!((&gap.file, &gap.name), (&None, &None));
    assert_eq!(gap.words, error.to_string());
    // So it is of a unit that would move.
    let rows = || {
        let owned = owns(&[(KNOWN, "legacy::K"), (GHOST, "legacy::Y")]);
        vec![owned, members_row(&[KNOWN]), holds_row(vec![hold.clone()])]
    };
    let error = fold_rows(rows(), &mut options(false)).unwrap_err();
    assert_eq!(error, FoldError::UnitUnknown { key: GHOST, name: Some("legacy::Y".into()) });
    let out = fold_rows(rows(), &mut options(true)).unwrap();
    assert_eq!(out.plan_gaps, [self::gap(PlanGapKind::Stayer, Some("legacy::Y"), &error)]);
    // A member that is no unit of its own has a name, and is not exported either.
    let member = OwnershipEntry {
        is_unit: false,
        unit: Some(KNOWN),
        ..owned(GHOST, KeyKind::Function, "legacy::K::m", false)
    };
    let entities = vec![owned(KNOWN, KeyKind::Class, "legacy::K", false), member];
    let rows = || {
        let owned = OwnershipFact { entities: entities.clone(), local: Vec::new() }.into_row();
        vec![owned, members_row(&[KNOWN]), holds_row(vec![hold.clone()])]
    };
    let error = fold_rows(rows(), &mut options(false)).unwrap_err();
    let out = fold_rows(rows(), &mut options(true)).unwrap();
    assert_eq!(out.plan_gaps, [self::gap(PlanGapKind::Stayer, Some("legacy::K::m"), &error)]);
    assert!(!out.stay_set.kept.contains(&GHOST));
}

/// A reader whose extract refused it, or that failed with `said`.
fn failed(observer: Digest, said: &str) -> Vec<u8> {
    let mut shard = shard_value(observer, Phase::Map, None, None);
    (shard.round, shard.inputs) = (0, None);
    shard.outcome.status = Status::Failed;
    said.clone_into(&mut shard.outcome.message);
    shard.to_bytes()
}

/// The plan is that of the other readers, and it is fresh although the refused one says
/// nothing of it. A reader that fails for another reason ends the fold as before.
#[test]
fn wp992_a_plan_is_made_without_a_reader_whose_extract_refused_it() {
    let (good, bad) = (d(0x10), d(0x20));
    let mut store = BTreeMap::new();
    let rows = vec![owns(&[(KNOWN, "legacy::K")]), members_row(&[KNOWN])];
    let blob = put_blob(&mut store, &FactBlob::new(b"/src/a.h".to_vec(), rows));
    let survey = make_shard(good, true, vec![blob]);
    let with = |said| NamedShards {
        items: vec![
            (good, "/src/a.cpp".into(), survey.clone()),
            (bad, "/src/b.cpp".into(), failed(bad, said)),
        ],
    };
    let alone = VecShards { items: vec![(good, Some(survey.clone()))] };
    let alone = fold(&alone, &store, &NoFiles, &mut options(false)).unwrap();
    let refused = &*refused_unit::message(SAID, None);
    let out = fold(&with(refused), &store, &NoFiles, &mut options(true)).unwrap();
    assert_eq!(out.root_digest, alone.root_digest);
    let file = Some(b"/src/b.cpp".to_vec());
    let gap = PlanGap {
        kind: PlanGapKind::Observer,
        what: bad,
        name: None,
        file,
        words: SAID.to_owned(),
        place: None,
    };
    assert_eq!(out.plan_gaps, [gap]);
    let planned = make_shard_consulted(good, true, vec![blob], out.root_digest, vec![]);
    let planned = VecShards { items: vec![(good, Some(planned)), (bad, None)] };
    let check = |list| {
        verify_basis_with_surveys(
            &out.basis,
            &out.parts_bytes,
            &planned,
            FailedMapSurveys { shards: &with(refused), round: 0, failed: &BTreeSet::from([bad]) },
            &store,
            &mut options(list),
        )
    };
    let fresh = check(true);
    assert!(matches!(fresh, Ok(BasisCheckOutcome::Fresh(_))), "{fresh:?}");
    assert!(check(false).is_err());
    // Without the line that marks a refusal its words are those of any worker that failed.
    for (said, list) in [(refused, false), ("the worker crashed", true), (SAID, true)] {
        let end = fold(&with(said), &store, &NoFiles, &mut options(list)).unwrap_err();
        let FoldError::ObserverErrors { observers } = end else { panic!("{said}: {end}") };
        assert_eq!(observers[0].observer, bad);
        assert_eq!(observers[0].first_error, refused_unit::words(said));
    }
}

/// WP-1007 (`spec/landed/migrate/WP-1007.md` §1, §4): the word that a refusal begins with is
/// its kind and nothing else. The gap has the place that the refusal is about. A line of the
/// policy that names nothing in the facts is told, for the refused reader can declare it.
#[test]
fn wp1007_the_fold_goes_on_whatever_word_a_refusal_begins_with() {
    let (good, bad) = (d(0x10), d(0x20));
    let mut store = BTreeMap::new();
    let rows = vec![owns(&[(KNOWN, "legacy::K")]), members_row(&[KNOWN])];
    let blob = put_blob(&mut store, &FactBlob::new(b"/src/a.h".to_vec(), rows));
    let survey = make_shard(good, true, vec![blob]);
    let place = Some((&b"/src/c.h"[..], 7));
    for (said, place, word) in [
        ("lookup_unknown: f() has a lookup that is not whole", place, "lookup_unknown"),
        ("ordinary_lookup_unknown: Some((1, 2)): why", place, "ordinary_lookup_unknown"),
        ("unit has no main file", None, "extract_refused"),
    ] {
        let message = refused_unit::message(said, place);
        let shards = NamedShards {
            items: vec![
                (good, "/src/a.cpp".into(), survey.clone()),
                (bad, "/src/b.cpp".into(), failed(bad, &message)),
            ],
        };
        let with = |list, policy: &str| {
            let mut opts = options(list);
            opts.policy = Policy::parse(policy).unwrap();
            fold(&shards, &store, &NoFiles, &mut opts)
        };
        let out = with(true, "").unwrap();
        let [gap] = &out.plan_gaps[..] else { panic!("{:?}", out.plan_gaps) };
        assert_eq!((gap.kind, gap.what, gap.word()), (PlanGapKind::Observer, bad, word));
        assert_eq!(gap.words, said);
        assert_eq!(gap.place, place.map(|(path, at)| (path.to_vec(), at)));
        assert_eq!((&out.mover_units[..], &out.unbound[..]), (&[KNOWN][..], &[][..]));
        let out = with(true, "stay legacy::K\nstay legacy::Other\n").unwrap();
        assert_eq!(out.stayer_units, [KNOWN]);
        let unbound: Vec<_> = out.unbound.iter().map(ToString::to_string).collect();
        assert_eq!(unbound, ["stay legacy::Other"]);
        let end = with(false, "").unwrap_err();
        assert!(matches!(end, FoldError::ObserverErrors { .. }), "{end}");
    }
    // Where each reader has its facts, such a line is wrong.
    let alone = VecShards { items: vec![(good, Some(survey))] };
    let mut opts = options(true);
    opts.policy = Policy::parse("stay legacy::Other").unwrap();
    let end = fold(&alone, &store, &NoFiles, &mut opts).unwrap_err();
    assert!(matches!(end, FoldError::PolicyNamesNothing { .. }), "{end}");
}

/// WP-1028 (`spec/landed/migrate/WP-1028.md` §1): the same for a reader that the front end did
/// not parse, or whose command line it refused.
#[test]
fn wp1028_a_plan_is_made_without_a_reader_that_does_not_parse() {
    let (good, bad) = (d(0x10), d(0x20));
    let mut store = BTreeMap::new();
    let rows = vec![owns(&[(KNOWN, "legacy::K")]), members_row(&[KNOWN])];
    let blob = put_blob(&mut store, &FactBlob::new(b"/src/a.h".to_vec(), rows));
    let survey = make_shard(good, true, vec![blob]);
    let alone = VecShards { items: vec![(good, Some(survey.clone()))] };
    let alone = fold(&alone, &store, &NoFiles, &mut options(false)).unwrap();
    let said = "/src/b.cpp:3:4: no such name";
    for (status, words) in [
        (Status::Diagnosed, "this unit did not parse: "),
        (Status::Rejected, "the front end refused the command: "),
    ] {
        let mut shard = shard_value(bad, Phase::Map, None, None);
        (shard.round, shard.inputs) = (0, None);
        (shard.outcome.status, shard.outcome.errors) = (status, 1);
        said.clone_into(&mut shard.outcome.message);
        let shards = NamedShards {
            items: vec![
                (good, "/src/a.cpp".into(), survey.clone()),
                (bad, "/src/b.cpp".into(), shard.to_bytes()),
            ],
        };
        let out = fold(&shards, &store, &NoFiles, &mut options(true)).unwrap();
        assert_eq!(out.root_digest, alone.root_digest, "{status:?}");
        assert_eq!(out.parts_bytes, alone.parts_bytes, "{status:?}");
        let [gap] = &out.plan_gaps[..] else { panic!("{:?}", out.plan_gaps) };
        assert_eq!((gap.kind, gap.what), (PlanGapKind::Unparsed, bad));
        assert_eq!((gap.word(), &gap.place), ("unit_not_parsed", &None));
        assert_eq!(gap.words, format!("{words}{said}"));
        let planned = make_shard_consulted(good, true, vec![blob], out.root_digest, vec![]);
        let planned = VecShards { items: vec![(good, Some(planned)), (bad, None)] };
        let failed = BTreeSet::from([bad]);
        let check = |list| {
            let surveys = FailedMapSurveys { shards: &shards, round: 0, failed: &failed };
            let (parts, mut opts) = (&out.parts_bytes, options(list));
            verify_basis_with_surveys(&out.basis, parts, &planned, surveys, &store, &mut opts)
        };
        let fresh = check(true);
        assert!(matches!(fresh, Ok(BasisCheckOutcome::Fresh(_))), "{fresh:?}");
        assert!(check(false).is_err());
        let end = fold(&shards, &store, &NoFiles, &mut options(false)).unwrap_err();
        let FoldError::ObserverErrors { observers } = end else { panic!("{end}") };
        assert_eq!((observers[0].observer, &*observers[0].first_error), (bad, said));
    }
}

/// The option alone changes nothing.
#[test]
fn wp992_a_plan_without_a_gap_is_the_same_with_the_option() {
    let rows = || vec![owns(&[(KNOWN, "legacy::K")]), members_row(&[KNOWN])];
    let [one, other] = [false, true].map(|list| fold_rows(rows(), &mut options(list)).unwrap());
    assert!(other.plan_gaps.is_empty());
    assert_eq!((one.root_digest, one.parts_bytes), (other.root_digest, other.parts_bytes));
}
