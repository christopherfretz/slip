//! Exercise the same capture and match as the driver. Each wrong twin
//! keeps every other comparison input, including the stored pre-image.
use super::*;
use crate::args::{self, Invocation};
use crate::migrate_run::{judge::FIRST_JUDGE_ROUND, passes::Base, publication::tests::golden_set};
use slip_exec::store::{Access, Store};
use slip_model::edits::{Piece, Side, TokenRange, tiers};
use slip_model::editset::InsertEdit;
use slip_model::migrate::MigrateRule;
use slip_model::transform::Transform;
use slip_model::{Phase, Plan, Shard, Status, json};
use slip_verify::run::migration::{CandidateReading, OrdinarySlots, PhysicalSite, SlotUse};
use std::{collections::BTreeMap, fs};

const OTHER: Digest = Digest([8; 32]);

pub(in crate::migrate_run::sweep) fn fixture(test: impl FnOnce(Input<'_>, Trials, Evidence)) {
    let dir = crate::case_scratch::Scratch::in_temp("wp529-restore").unwrap();
    let store = Store::open(&dir, Access::Exclusive).unwrap();
    let opts = "migrate run --plan abc --owned /s --from legacy --to acme --site-ladders --judge-rounds 8 --passes 2";
    let words: Vec<_> = opts.split_whitespace().map(Into::into).collect();
    let Invocation::MigrateRun(args) = args::parse(&words).unwrap() else { unreachable!() };
    let plan = Plan::from_json(
        &json::parse(include_bytes!("../../../../../slip_model/tests/golden/plan.json")).unwrap(),
    )
    .unwrap();
    let request = Transform::from_json(
        &json::parse(include_bytes!(
            "../../../../../slip_model/tests/golden/transform-rename.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let plan_id = Digest([5; 32]);
    let reader = plan.observers[0].id;
    let mut map = Shard::from_json(
        &json::parse(include_bytes!("../../../../../slip_model/tests/golden/shard.json")).unwrap(),
    )
    .unwrap();
    map.observer = reader;
    map.round = FIRST_JUDGE_ROUND;
    map.outcome.status = Status::Ok;
    map.outcome.errors = 0;
    map.outcome.message.clear();
    let path = store.shard_path(&plan_id, Phase::Map, map.round, &reader);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let bytes = map.to_bytes();
    fs::write(path, &bytes).unwrap();
    let mut evidence = Evidence::new();
    evidence.pre_shards.insert(reader, slip_model::formats::content_id(&bytes).unwrap());

    let mut set = golden_set();
    set.insertions.edits.push(InsertEdit {
        file: 0,
        at: 2,
        side: Side::After,
        rank: 0,
        token: TokenRange { lo: 1, hi: 2 },
        pieces: vec![Piece::Literal(b"using ::legacy::f;".to_vec())],
        subjects: vec![OTHER],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![reader],
    });
    let trials = Trials::with_import(&set, OTHER);
    let basis = Basis {
        store: &store,
        plan: &plan,
        plan_id,
        selected: &plan.observers[..1],
        selection: &[0],
        withheld: &BTreeSet::new(),
        request: (set.transform, &request),
        round: 1,
        args: &args,
        pass: None,
        ordinary: &set,
        directive_fallback: &BTreeSet::new(),
        tracks: &[],
        retained: &BTreeSet::new(),
        heads: &BTreeSet::new(),
    };
    let site = CandidateSite {
        location: PhysicalSite { path: b"/s/a.cpp".to_vec(), lo: 7, hi: 9, pre_content: OTHER },
        ordinary: Some(OrdinarySlots {
            lo: 7,
            hi: 9,
            indices: BTreeMap::from([(1, SlotUse::CandidateOnly)]),
        }),
        readers: Some(BTreeMap::from([(reader, CandidateReading::Slot(1))])),
    };
    let input = Input {
        basis: &basis,
        overlay_id: Digest([6; 32]),
        declared_id: Digest([7; 32]),
        sites: &[site],
        created: &trials.created(&set),
        set: &set,
    };
    test(input, trials, evidence);
}

#[test]
fn wp529_same_image_requires_the_declaration_and_created_keys() {
    fixture(|input, trials, evidence| {
        let saved = ControlInputs::capture(&input, &trials, true, &evidence).unwrap();
        assert!(saved.matches(&input, &trials));
        assert!(!saved.matches(&Input { declared_id: OTHER, ..input }, &trials));
        let mut created = input.created.clone();
        created.insert(OTHER);
        assert!(!saved.matches(&Input { created: &created, ..input }, &trials));
    });
}

#[test]
fn wp529_same_created_keys_do_not_cover_a_changed_import_target() {
    fixture(|input, trials, evidence| {
        let saved = ControlInputs::capture(&input, &trials, true, &evidence).unwrap();
        let changed = Trials::with_import(input.set, Digest([9; 32]));
        assert_eq!(&changed.created(input.set), input.created);
        assert!(saved.matches(&input, &trials));
        assert!(!saved.matches(&input, &changed));
    });
}

#[test]
fn wp529_same_image_requires_the_exact_site_readers_and_slots() {
    fixture(|input, trials, evidence| {
        let saved = ControlInputs::capture(&input, &trials, true, &evidence).unwrap();
        let check = |site| assert!(!saved.matches(&Input { sites: &[site], ..input }, &trials));
        let mut changed = input.sites[0].clone();
        *changed.readers.as_mut().unwrap().values_mut().next().unwrap() =
            CandidateReading::BaseInputs;
        check(changed);
        let mut changed = input.sites[0].clone();
        changed.ordinary.as_mut().unwrap().indices.insert(1, SlotUse::AlsoUnconditional);
        check(changed);
        let mut changed = input.sites[0].clone();
        changed.location.lo += 1;
        check(changed);
    });
}

#[test]
fn wp529_a_changed_plan_reader_tool_or_verification_setting_requires_a_judge() {
    fixture(|input, trials, evidence| {
        let mut saved = ControlInputs::capture(&input, &trials, true, &evidence).unwrap();
        assert!(!saved.matches(&Input { overlay_id: OTHER, ..input }, &trials));
        let check = |basis| assert!(!saved.matches(&Input { basis: &basis, ..input }, &trials));
        check(Basis { plan_id: OTHER, ..*input.basis });
        check(Basis { selected: &input.basis.plan.observers[1..], ..*input.basis });
        let mut args = input.basis.args.clone();
        args.run.worker_jobs += 1;
        check(Basis { args: &args, ..*input.basis });
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let pass = Base { pass: 1, rule: &rule, bank: None };
        check(Basis { pass: Some(&pass), ..*input.basis });
        let last = Base { pass: 2, rule: &rule, bank: None };
        check(Basis { pass: Some(&last), round: 2, ..*input.basis });
        saved.key.tool = OTHER;
        assert!(!saved.matches(&input, &trials));
    });
}

#[test]
fn wp529_incomplete_controls_are_never_retained() {
    fixture(|input, trials, mut evidence| {
        let capture = |complete, e: &Evidence| ControlInputs::capture(&input, &trials, complete, e);
        assert!(capture(true, &evidence).is_some());
        assert!(capture(false, &evidence).is_none());
        evidence.missing = true;
        assert!(capture(true, &evidence).is_none());
        evidence.missing = false;
        evidence.incomplete = true;
        assert!(capture(true, &evidence).is_none());
    });
}

#[test]
fn wp529_a_missing_pre_image_requires_a_judge_despite_matching_settings() {
    fixture(|input, trials, evidence| {
        let saved = ControlInputs::capture(&input, &trials, true, &evidence).unwrap();
        assert!(saved.matches(&input, &trials));
        let basis = input.basis;
        let reader = basis.selected[0].id;
        let path = basis.store.shard_path(&basis.plan_id, Phase::Map, FIRST_JUDGE_ROUND, &reader);
        fs::remove_file(path).unwrap();
        assert!(!saved.matches(&input, &trials));
    });
}
