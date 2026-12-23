//! W1 stayer runs at the fold (design 194r §2.3 and §2.6, `spec/migrate.md` §4.4;
//! WP-300): runs are decided from the basis' member rows only, never from file
//! bytes; rule H-F is literal (a stayer is covered by a run or its root refuses
//! `stay_not_honoured`); kind 41 carries each root's pin set.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    BASIS_FILE_EXT_ROOT_MOVERS, BarrierKind, BlockDisposition, BlockRefusalKind, FACT_KIND_MEMBERS,
    FACT_KIND_READING, FactBlob, FactRow, Facts, LocalResident, MemberBarrier, MemberUnit,
    MembersFact, MigrateRule, NamespaceOpening, OpeningRole, OwnershipEntry, OwnershipFact,
    ReadInstance, ReadingFact, RootMovers, StayReason, StayerRun, UnnamedUnit, local_unit_key,
};
use slip_model::{Digest, Outcome, Phase, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::fold::{
    Derived, FileSource, FoldContext, FoldError, FoldOptions, FoldOutput, FoldRule, NoFiles, Wraps,
    fold,
};

const FILE: &[u8] = b"/src/m.h";

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

struct VecShards {
    items: Vec<(Digest, Option<Vec<u8>>)>,
}

impl Shards for VecShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(self.items[index].1.clone())
    }
    fn len(&self) -> usize {
        self.items.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.items[index].0
    }
}

fn make_shard(observer: Digest, mut blobs: Vec<Digest>) -> Vec<u8> {
    blobs.sort();
    blobs.dedup();
    Shard {
        observer,
        phase: Phase::Map,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters: Vec::new(),
        digests: None,
        verdict: None,
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: Some(Facts { rule: rule(), pp_complete: true, blobs }),
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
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
    }
    .to_bytes()
}

/// An ownership that owns nothing: no input needs a reading, while synthetic `/`
/// paths are listed.
fn no_owned() -> slip_model::transform::Ownership {
    slip_model::transform::Ownership {
        owned: Vec::new(),
        readonly: vec![b"/".to_vec()],
        rebuilt: Vec::new(),
    }
}

/// A unit `legacy::<name>` that stays (a dependency entity) or moves.
fn ent(key: Digest, stays: bool, name: &str) -> OwnershipEntry {
    OwnershipEntry {
        key,
        kind: KeyKind::Class,
        dependency: stays,
        rebuilt_opening: false,
        is_unit: true,
        unit: None,
        designator: None,
        designator_known: true,
        name: format!("legacy::{name}"),
        namespace_path: vec![b"legacy".to_vec()],
    }
}

fn mem(lo: u64, hi: u64, key: Digest) -> MemberUnit {
    MemberUnit { lo, hi, key }
}

fn bar(lo: u64, hi: u64, kind: BarrierKind) -> MemberBarrier {
    MemberBarrier { lo, hi, kind }
}

/// An opening of `path` at `open` whose body is `[open + 2, close - 1)`, named at
/// `[open, open + 1)`.
fn opening(
    path: &[&str],
    open: u64,
    close: u64,
    members: Vec<MemberUnit>,
    barriers: Vec<MemberBarrier>,
) -> NamespaceOpening {
    NamespaceOpening {
        macro_placements: Vec::new(),
        namespace_path: path.iter().map(|p| p.as_bytes().to_vec()).collect(),
        is_inline: false,
        owned_macro: false,
        open_offset: open,
        body_lo: open + 2,
        body_hi: close - 1,
        close_offset: close,
        name: Some((open, open + 1)),
        members,
        barriers,
        has_skipped_group: false,
        in_included_root: false,
        unkeyed: Vec::new(),
        unnamed: Vec::new(),
    }
}

/// The complete, spelled reading of `openings` (one instance), as the extract
/// writes it for a file it reads once.
fn reading(openings: &[NamespaceOpening]) -> ReadingFact {
    let paths: Vec<Vec<Vec<u8>>> = openings
        .iter()
        .map(|o| o.namespace_path.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut roles: Vec<OpeningRole> = openings
        .iter()
        .map(|o| OpeningRole {
            open: o.open_offset,
            component: (0, 1),
            path: paths.binary_search(&o.namespace_path).unwrap() as u64,
            name: o.name,
            spelled: true,
            inline: o.is_inline,
            in_included_root: o.in_included_root,
            under_from: false,
            complete: None,
        })
        .collect();
    roles.sort_unstable();
    let rf = ReadingFact {
        paths,
        probed_only: false,
        instances: vec![ReadInstance { opaque: false, skipped: Vec::new(), roles }],
    };
    rf.validate().unwrap();
    rf
}

/// Stores the blob of `FILE` holding `ents` and `openings`, and returns its id.
fn put(
    store: &mut BTreeMap<Digest, Vec<u8>>,
    mut ents: Vec<OwnershipEntry>,
    openings: Vec<NamespaceOpening>,
) -> Digest {
    ents.sort_by_key(|e| e.key);
    let mut rows = vec![
        OwnershipFact { entities: ents, local: Vec::new() }.into_row(),
        reading(&openings).into_row(),
        MembersFact { outside: Vec::new(), openings }.into_row(),
    ];
    rows.sort_by_key(|r| r.kind);
    assert!(rows.iter().any(|r| r.kind == FACT_KIND_MEMBERS));
    assert!(rows.iter().any(|r| r.kind == FACT_KIND_READING));
    let bytes = FactBlob::new(FILE.to_vec(), rows).to_bytes();
    let id = content_digest(&bytes);
    store.entry(id).or_insert(bytes);
    id
}

fn opts() -> FoldOptions {
    FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired)
}

/// Folds one observer's view: `ents` and `openings` of `FILE`.
fn fold_one(ents: Vec<OwnershipEntry>, openings: Vec<NamespaceOpening>) -> FoldOutput {
    let mut store = BTreeMap::new();
    let b = put(&mut store, ents, openings);
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), vec![b])))] };
    fold(&shards, &store, &NoFiles, &mut opts()).unwrap()
}

fn runs_at(out: &FoldOutput, open: u64) -> Vec<StayerRun> {
    out.file_parts[FILE].block(open).expect("block").runs.clone()
}

fn kind41(out: &FoldOutput) -> Option<RootMovers> {
    out.file_parts
        .get(FILE)
        .and_then(|p| p.extension(BASIS_FILE_EXT_ROOT_MOVERS))
        .map(|b| RootMovers::from_bytes(b).unwrap())
}

fn run(lo: u64, hi: u64, keys: &[Digest]) -> StayerRun {
    StayerRun { lo, hi, keys: keys.to_vec() }
}

/// The refusal kinds recorded on the root opening at `open`.
fn refusals_at(out: &FoldOutput, open: u64) -> Vec<(u64, u64, BlockRefusalKind, Vec<Digest>)> {
    out.file_parts[FILE]
        .block(open)
        .expect("block")
        .refusals
        .iter()
        .map(|r| (r.lo, r.hi, r.kind, r.pins.clone()))
        .collect()
}

// Keys: stayers 1..=4, movers 9..=11.
const S1: u8 = 1;
const S2: u8 = 2;
const S3: u8 = 3;
const M1: u8 = 9;
const M2: u8 = 10;

#[test]
fn adjacent_stayers_one_run() {
    let out = fold_one(
        vec![ent(d(S1), true, "S1"), ent(d(S2), true, "S2"), ent(d(M1), false, "M1")],
        vec![opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(S1)), mem(45, 55, d(S2)), mem(60, 75, d(M1))],
            Vec::new(),
        )],
    );
    let block = out.file_parts[FILE].block(0).unwrap();
    assert_eq!(block.disposition, BlockDisposition::Mixed);
    assert!(block.refusals.is_empty(), "{:?}", block.refusals);
    assert_eq!(block.runs, vec![run(20, 55, &[d(S1), d(S2)])]);
    // Kind 41: the root's pin set (its subtree movers) and the blocks with runs.
    let k41 = kind41(&out).expect("kind 41");
    assert_eq!(k41.roots.len(), 1);
    assert_eq!(k41.roots[0].open_offset, 0);
    assert_eq!(k41.roots[0].movers, vec![d(M1)]);
    assert_eq!(k41.roots[0].blocks, vec![0]);
}

#[test]
fn mover_ends_run() {
    let out = fold_one(
        vec![ent(d(S1), true, "S1"), ent(d(S2), true, "S2"), ent(d(M1), false, "M1")],
        vec![opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(S1)), mem(35, 40, d(M1)), mem(45, 55, d(S2))],
            Vec::new(),
        )],
    );
    assert_eq!(runs_at(&out, 0), vec![run(20, 30, &[d(S1)]), run(45, 55, &[d(S2)])]);
}

#[test]
fn nested_opening_ends_run() {
    // `legacy { S1; namespace inner { M1 } S2; }`: the nested opening (all movers)
    // lies between the two stayers, so they are two runs of the root.
    let out = fold_one(
        vec![
            ent(d(S1), true, "S1"),
            ent(d(S2), true, "S2"),
            OwnershipEntry {
                name: "legacy::inner::M1".to_owned(),
                namespace_path: vec![b"legacy".to_vec(), b"inner".to_vec()],
                ..ent(d(M1), false, "")
            },
        ],
        vec![
            opening(&["legacy"], 0, 200, vec![mem(20, 30, d(S1)), mem(90, 100, d(S2))], Vec::new()),
            opening(&["legacy", "inner"], 40, 80, vec![mem(50, 60, d(M1))], Vec::new()),
        ],
    );
    assert_eq!(runs_at(&out, 0), vec![run(20, 30, &[d(S1)]), run(90, 100, &[d(S2)])]);
    assert!(runs_at(&out, 40).is_empty());
    let k41 = kind41(&out).expect("kind 41");
    assert_eq!(k41.roots[0].blocks, vec![0]);
    assert_eq!(k41.roots[0].movers, vec![d(M1)]);
}

#[test]
fn wp430_enclosure_cannot_absorb_a_nested_opening() {
    let outside = d(11);
    for child_open in [72, 42] {
        let out = fold_one(
            vec![
                ent(d(S1), true, "S1"),
                ent(d(M1), false, "M1"),
                ent(outside, false, "outside"),
                OwnershipEntry {
                    name: "legacy::inner::M2".to_owned(),
                    namespace_path: vec![b"legacy".to_vec(), b"inner".to_vec()],
                    ..ent(d(M2), false, "")
                },
            ],
            vec![
                opening(
                    &["legacy"],
                    0,
                    100,
                    vec![mem(20, 30, d(S1)), mem(33, 39, d(M1)), mem(91, 95, outside)],
                    vec![
                        bar(12, 65, BarrierKind::ConditionalEnvelope),
                        bar(20, 30, BarrierKind::MacroExpansion),
                    ],
                ),
                opening(
                    &["legacy", "inner"],
                    child_open,
                    child_open + 16,
                    vec![mem(child_open + 4, child_open + 9, d(M2))],
                    Vec::new(),
                ),
            ],
        );
        let expected_pins =
            if child_open == 72 { vec![d(M1)] } else { vec![d(M1), d(M2), outside] };
        assert_eq!(
            refusals_at(&out, 0),
            [(0, 100, BlockRefusalKind::StayNotHonoured, expected_pins)]
        );
    }
}

#[test]
fn nested_opening_with_stayer_runs_in_its_own_block() {
    // `legacy { M1; namespace inner { S3 } }`: the nested opening holds the run;
    // kind 41 is keyed by the root and lists only the opening with runs.
    let out = fold_one(
        vec![
            ent(d(M1), false, "M1"),
            OwnershipEntry {
                name: "legacy::inner::S3".to_owned(),
                namespace_path: vec![b"legacy".to_vec(), b"inner".to_vec()],
                ..ent(d(S3), true, "")
            },
        ],
        vec![
            opening(&["legacy"], 0, 200, vec![mem(20, 30, d(M1))], Vec::new()),
            opening(&["legacy", "inner"], 40, 80, vec![mem(50, 60, d(S3))], Vec::new()),
        ],
    );
    assert!(runs_at(&out, 0).is_empty());
    assert_eq!(runs_at(&out, 40), vec![run(50, 60, &[d(S3)])]);
    let k41 = kind41(&out).expect("kind 41");
    assert_eq!(k41.roots.len(), 1);
    assert_eq!(k41.roots[0].open_offset, 0);
    assert_eq!(k41.roots[0].blocks, vec![40]);
    assert_eq!(k41.roots[0].movers, vec![d(M1)]);
}

/// Every barrier kind but `Directive` ends a run, as a span between two stayers
/// and as a point (M15). (`ForeignOpening` keeps its root whole at the fold, so
/// no run is left to end: the root refuses.)
#[test]
fn barrier_ends_run() {
    let fixture = |lo: u64, hi: u64, kind: BarrierKind| {
        fold_one(
            vec![ent(d(S1), true, "S1"), ent(d(S2), true, "S2"), ent(d(M1), false, "M1")],
            vec![opening(
                &["legacy"],
                0,
                100,
                vec![mem(20, 30, d(S1)), mem(45, 55, d(S2)), mem(60, 75, d(M1))],
                vec![bar(lo, hi, kind)],
            )],
        )
    };
    for kind in [
        BarrierKind::Include,
        BarrierKind::MacroExpansion,
        BarrierKind::Unrecognised,
        BarrierKind::SkippedGroup,
    ] {
        for (lo, hi) in [(35, 40), (37, 37)] {
            let out = fixture(lo, hi, kind);
            let block = out.file_parts[FILE].block(0).unwrap();
            assert_eq!(
                block.runs,
                vec![run(20, 30, &[d(S1)]), run(45, 55, &[d(S2)])],
                "{kind:?} at {lo}..{hi}: {:?}",
                block.refusals
            );
        }
    }
    for (lo, hi) in [(35, 40), (37, 37)] {
        let out = fixture(lo, hi, BarrierKind::ForeignOpening);
        assert!(runs_at(&out, 0).is_empty());
        assert!(
            refusals_at(&out, 0).iter().any(|r| r.2 == BlockRefusalKind::StayNotHonoured),
            "{:?}",
            refusals_at(&out, 0)
        );
        assert!(kind41(&out).is_none());
    }
}

/// A `Directive` barrier row (a `#define` between two stayers) lies inside a run
/// (M16); conditional balance is the map's (P-cond).
#[test]
fn directive_inside_run() {
    for (lo, hi) in [(35, 40), (37, 37)] {
        let out = fold_one(
            vec![ent(d(S1), true, "S1"), ent(d(S2), true, "S2"), ent(d(M1), false, "M1")],
            vec![opening(
                &["legacy"],
                0,
                100,
                vec![mem(20, 30, d(S1)), mem(45, 55, d(S2)), mem(60, 75, d(M1))],
                vec![bar(lo, hi, BarrierKind::Directive)],
            )],
        );
        assert_eq!(runs_at(&out, 0), vec![run(20, 55, &[d(S1), d(S2)])], "{lo}..{hi}");
    }
}

/// A stayer inside a barrier span is in no run, so rule H-F refuses the root
/// `stay_not_honoured`, pinning its movers; no run and no kind 41 row remain. With
/// a mover at the same macro span (a refused `macro_body` span), the refused span
/// does not count as covered (M17).
#[test]
fn stayer_in_barrier_refuses_root() {
    // A stayer written by a macro invocation (the barrier's span).
    let out = fold_one(
        vec![ent(d(S1), true, "S1"), ent(d(S2), true, "S2"), ent(d(M1), false, "M1")],
        vec![opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(S1)), mem(44, 56, d(S2)), mem(60, 75, d(M1))],
            vec![bar(44, 56, BarrierKind::MacroExpansion)],
        )],
    );
    assert!(runs_at(&out, 0).is_empty());
    assert_eq!(
        refusals_at(&out, 0),
        vec![(0, 100, BlockRefusalKind::StayNotHonoured, vec![d(M1)])]
    );
    assert!(kind41(&out).is_none());

    // One macro invocation writes a stayer and a mover: `macro_body` at its span,
    // and the stayer is still uncovered, so the root refuses `stay_not_honoured` too.
    let out = fold_one(
        vec![ent(d(S1), true, "S1"), ent(d(S2), true, "S2"), ent(d(M2), false, "M2")],
        vec![opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(S1)), mem(44, 56, d(S2)), mem(44, 56, d(M2))],
            vec![bar(44, 56, BarrierKind::MacroExpansion)],
        )],
    );
    assert!(runs_at(&out, 0).is_empty());
    let refusals = refusals_at(&out, 0);
    assert!(
        refusals.contains(&(0, 100, BlockRefusalKind::StayNotHonoured, vec![d(M2)])),
        "{refusals:?}"
    );
    assert!(refusals.contains(&(44, 56, BlockRefusalKind::MacroBody, vec![d(M2)])), "{refusals:?}");
    assert!(kind41(&out).is_none());
}

/// H-F is literal: a stayer at a span refused `include_split` (one text read as a
/// stayer and as a mover, MF1) is not covered, so the root also refuses
/// `stay_not_honoured` (FR6's over-stay ruling is reverted).
#[test]
fn hf_literal_cover() {
    let out = fold_one(
        vec![ent(d(S1), true, "S1"), ent(d(S2), true, "S2"), ent(d(M2), false, "M2")],
        vec![opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(S1)), mem(44, 56, d(S2)), mem(44, 56, d(M2))],
            Vec::new(),
        )],
    );
    let refusals = refusals_at(&out, 0);
    assert!(
        refusals.contains(&(0, 100, BlockRefusalKind::StayNotHonoured, vec![d(M2)])),
        "{refusals:?}"
    );
    assert!(
        refusals.contains(&(44, 56, BlockRefusalKind::IncludeSplit, vec![d(M2)])),
        "{refusals:?}"
    );
    assert!(runs_at(&out, 0).is_empty());
}

/// Same rows, different bytes between them (blank, `;`, an unclosed comment, no
/// file at all): the same runs and the same basis; no file is read.
#[test]
fn runs_independent_of_file_bytes() {
    struct Bytes(Option<Vec<u8>>, std::sync::atomic::AtomicUsize);
    impl FileSource for Bytes {
        fn read_file(&self, _path: &[u8]) -> Result<Option<Vec<u8>>, String> {
            self.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(self.0.clone())
        }
    }
    let mut store = BTreeMap::new();
    let b = put(
        &mut store,
        vec![ent(d(S1), true, "S1"), ent(d(S2), true, "S2"), ent(d(M1), false, "M1")],
        vec![opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(S1)), mem(45, 55, d(S2)), mem(60, 75, d(M1))],
            Vec::new(),
        )],
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), vec![b])))] };
    let mut blank = vec![b' '; 100];
    blank[32..40].copy_from_slice(b"/* ok */");
    let mut token = vec![b' '; 100];
    token[35] = b';';
    let mut open_comment = vec![b' '; 100];
    open_comment[32..36].copy_from_slice(b"/* x");
    let mut digests = BTreeSet::new();
    for bytes in [None, Some(blank), Some(token), Some(open_comment), Some(Vec::new())] {
        let files = Bytes(bytes, std::sync::atomic::AtomicUsize::new(0));
        let out = fold(&shards, &store, &files, &mut opts()).unwrap();
        assert_eq!(runs_at(&out, 0), vec![run(20, 55, &[d(S1), d(S2)])]);
        assert_eq!(files.1.load(std::sync::atomic::Ordering::Relaxed), 0, "a file was read");
        digests.insert(out.root_digest);
    }
    assert_eq!(digests.len(), 1);
}

/// Two observers with different member sets: the runs are the joined rows', and
/// kind 41's pins are every observer's movers (one answer for all observers).
#[test]
fn runs_from_basis_two_observers() {
    let mut store = BTreeMap::new();
    let ents = || {
        vec![
            ent(d(S1), true, "S1"),
            ent(d(S2), true, "S2"),
            ent(d(M1), false, "M1"),
            ent(d(M2), false, "M2"),
        ]
    };
    // Observer A sees S1, S2 and M1; observer B sees S1, M2 between S1 and S2, and S2.
    let a = put(
        &mut store,
        ents(),
        vec![opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(S1)), mem(45, 55, d(S2)), mem(60, 75, d(M1))],
            Vec::new(),
        )],
    );
    let b = put(
        &mut store,
        ents(),
        vec![opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(S1)), mem(35, 40, d(M2)), mem(45, 55, d(S2))],
            Vec::new(),
        )],
    );
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), vec![a]))),
            (d(0x11), Some(make_shard(d(0x11), vec![b]))),
        ],
    };
    let out = fold(&shards, &store, &NoFiles, &mut opts()).unwrap();
    assert_eq!(runs_at(&out, 0), vec![run(20, 30, &[d(S1)]), run(45, 55, &[d(S2)])]);
    let k41 = kind41(&out).expect("kind 41");
    assert_eq!(k41.roots[0].movers, vec![d(M1), d(M2)]);
}

/// A pluggable rule's extension row coexists with kind 41 in kind order; a rule
/// that emits kind 41 itself is a duplicate (a fold error).
#[test]
fn sections_coexist() {
    struct Emit(u64);
    impl FoldRule for Emit {
        fn name(&self) -> &'static str {
            "emit"
        }
        fn fact_kinds(&self) -> &[u64] {
            &[]
        }
        fn ingest(&mut self, _: &[u8], _: u64, _: &[u8], _: u64) -> Result<(), String> {
            Ok(())
        }
        fn step_stay(&mut self, _: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
            Ok(Vec::new())
        }
        fn finish_file(&mut self, _: &[u8], _: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
            Ok(vec![FactRow { kind: self.0, payload: b"x".to_vec() }])
        }
        fn finish_root(&mut self, _: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
            Ok(Vec::new())
        }
    }
    let mut store = BTreeMap::new();
    let b = put(
        &mut store,
        vec![ent(d(S1), true, "S1"), ent(d(M1), false, "M1")],
        vec![opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(S1)), mem(60, 75, d(M1))],
            Vec::new(),
        )],
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), vec![b])))] };

    let mut o = opts();
    o.rules.push(Box::new(Emit(BASIS_FILE_EXT_ROOT_MOVERS + 1)));
    let out = fold(&shards, &store, &NoFiles, &mut o).unwrap();
    let kinds: Vec<u64> = out.file_parts[FILE].extensions.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, vec![BASIS_FILE_EXT_ROOT_MOVERS, BASIS_FILE_EXT_ROOT_MOVERS + 1]);
    assert_eq!(kind41(&out).unwrap().roots[0].movers, vec![d(M1)]);

    let mut o = opts();
    o.rules.push(Box::new(Emit(BASIS_FILE_EXT_ROOT_MOVERS)));
    let err = fold(&shards, &store, &NoFiles, &mut o).unwrap_err();
    assert!(
        matches!(&err, FoldError::RuleError { detail, .. } if detail.contains("duplicate extension row kind 41")),
        "{err:?}"
    );
}

/// Under `Unwired` (the test mode, main's plan before WP-300) no run is computed and
/// every `Mixed` root refuses; no kind 41 row is written.
#[test]
fn unwired_writes_no_runs_and_no_kind41() {
    let mut store = BTreeMap::new();
    let b = put(
        &mut store,
        vec![ent(d(S1), true, "S1"), ent(d(M1), false, "M1")],
        vec![opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(S1)), mem(60, 75, d(M1))],
            Vec::new(),
        )],
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), vec![b])))] };
    let mut o = FoldOptions::new(rule(), no_owned(), Wraps::Unwired, Derived::Unwired);
    let out = fold(&shards, &store, &NoFiles, &mut o).unwrap();
    assert!(runs_at(&out, 0).is_empty());
    assert_eq!(
        refusals_at(&out, 0),
        vec![(0, 100, BlockRefusalKind::StayNotHonoured, vec![d(M1)])]
    );
    assert!(kind41(&out).is_none());
}

/// WP-625 (`spec/landed/migrate/WP-625.md`, "A refused name in a `using enum` or a
/// `static_assert`"): a pinned declaration with no name stays in a run of its own, and is
/// kept by its key, or by its key and file when it is local to the translation unit.
/// Text that a macro writes is in no run, so its root refuses.
#[test]
fn wp625_a_pinned_declaration_with_no_name_is_kept() {
    let raw = d(20);
    let folded = |flags: u8, kind: BarrierKind| {
        let unit = UnnamedUnit { lo: 35, hi: 40, key: raw, flags };
        let mut root = opening(
            &["legacy"],
            0,
            100,
            vec![mem(20, 30, d(M1)), mem(45, 55, d(M2))],
            vec![bar(35, 40, kind)],
        );
        let pin = unit.unit_id(FILE);
        root.unnamed = vec![unit];
        let mut store = BTreeMap::new();
        let ents = vec![ent(d(M1), false, "M1"), ent(d(M2), false, "M2")];
        let b = put(&mut store, ents, vec![root]);
        let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), vec![b])))] };
        let mut opts = opts();
        opts.pins = vec![pin];
        fold(&shards, &store, &NoFiles, &mut opts).unwrap()
    };
    let local = local_unit_key(&raw, FILE);
    for (flags, id) in [
        (0, raw),
        (UnnamedUnit::USING_ENUM, raw),
        (UnnamedUnit::TU_LOCAL, local),
        (UnnamedUnit::USING_ENUM | UnnamedUnit::TU_LOCAL, local),
    ] {
        let out = folded(flags, BarrierKind::Unrecognised);
        assert!(refusals_at(&out, 0).is_empty(), "{flags}: {:?}", refusals_at(&out, 0));
        assert_eq!(runs_at(&out, 0), [run(35, 40, &[id])], "{flags}");
        let (kept, local_kept) = if id == raw {
            (vec![raw], Vec::new())
        } else {
            (Vec::new(), vec![LocalResident { key: raw, file: FILE.to_vec() }])
        };
        assert_eq!(out.stay_set.kept, kept, "{flags}");
        assert_eq!(out.stay_set.local_kept, local_kept, "{flags}");

        let out = folded(flags, BarrierKind::MacroExpansion);
        assert_eq!(
            refusals_at(&out, 0),
            [(0, 100, BlockRefusalKind::StayNotHonoured, vec![d(M1), d(M2)])],
            "{flags}"
        );
    }
}
