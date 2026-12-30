//! WP-992 (`spec/landed/migrate/WP-992.md` §1): with `list_plan_gaps` the fold goes on
//! past a unit that it cannot place, and says so. Without it each of these fails.
use super::*;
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
    PlanGap { kind, what: GHOST, name: name.map(Into::into), file, words: error.to_string() }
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
    let out = fold(&with(SAID), &store, &NoFiles, &mut options(true)).unwrap();
    assert_eq!(out.root_digest, alone.root_digest);
    let file = Some(b"/src/b.cpp".to_vec());
    let gap = PlanGap {
        kind: PlanGapKind::Observer,
        what: bad,
        name: None,
        file,
        words: SAID.to_owned(),
    };
    assert_eq!(out.plan_gaps, [gap]);
    let planned = make_shard_consulted(good, true, vec![blob], out.root_digest, vec![]);
    let planned = VecShards { items: vec![(good, Some(planned)), (bad, None)] };
    let check = |list| {
        verify_basis_with_surveys(
            &out.basis,
            &out.parts_bytes,
            &planned,
            FailedMapSurveys { shards: &with(SAID), round: 0, failed: &BTreeSet::from([bad]) },
            &store,
            &mut options(list),
        )
    };
    let fresh = check(true);
    assert!(matches!(fresh, Ok(BasisCheckOutcome::Fresh(_))), "{fresh:?}");
    assert!(check(false).is_err());
    for (said, list) in [(SAID, false), ("the worker crashed", true), ("a unit_unknown: b", true)] {
        let end = fold(&with(said), &store, &NoFiles, &mut options(list)).unwrap_err();
        let FoldError::ObserverErrors { observers } = end else { panic!("{said}: {end}") };
        assert_eq!(observers[0].observer, bad);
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
