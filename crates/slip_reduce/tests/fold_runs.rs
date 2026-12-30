//! W1 stayer runs at the fold (design 194r §2.3 and §2.6, `spec/migrate.md` §4.4;
//! WP-300): runs are decided from the basis' member rows only, never from file
//! bytes; rule H-F is literal (a stayer is covered by a run or its root refuses
//! `stay_not_honoured`); kind 41 carries each root's pin set.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    BASIS_FILE_EXT_MACRO_ROOT_CUTS, BASIS_FILE_EXT_ROOT_MOVERS, BarrierKind, BlockDisposition,
    BlockRefusalKind, FACT_KIND_MEMBERS, FACT_KIND_READING, FactBlob, FactRow, Facts,
    MacroOpeningFate, MacroOpeningUse, MacroRootCuts, MemberBarrier, MemberUnit, MembersFact,
    MigrateRule, NamespaceOpening, OpeningRole, OwnershipEntry, OwnershipFact, ReadInstance,
    ReadingFact, RootMovers, StayReason, StayerRun, UnnamedUnit,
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
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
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
    ents: Vec<OwnershipEntry>,
    openings: Vec<NamespaceOpening>,
) -> Digest {
    put_beside(store, ents, openings, Vec::new())
}

/// The same with more `rows`.
fn put_beside(
    store: &mut BTreeMap<Digest, Vec<u8>>,
    mut ents: Vec<OwnershipEntry>,
    openings: Vec<NamespaceOpening>,
    more: Vec<FactRow>,
) -> Digest {
    ents.sort_by_key(|e| e.key);
    let mut rows = vec![
        OwnershipFact { entities: ents, local: Vec::new() }.into_row(),
        reading(&openings).into_row(),
        MembersFact { outside: Vec::new(), openings }.into_row(),
    ];
    rows.extend(more);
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

/// Folds one observer's view of `FILE` with these `rows`.
fn fold_rows(store: &mut BTreeMap<Digest, Vec<u8>>, mut rows: Vec<FactRow>) -> FoldOutput {
    rows.sort_by_key(|r| r.kind);
    let bytes = FactBlob::new(FILE.to_vec(), rows).to_bytes();
    let id = content_digest(&bytes);
    store.insert(id, bytes);
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), vec![id])))] };
    fold(&shards, &*store, &NoFiles, &mut opts()).unwrap()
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
    // `legacy { M1; namespace inner { M2; S3 } }`: the nested opening holds the run;
    // kind 41 is keyed by the root and lists only the opening with runs.
    let inner = |key, stays| OwnershipEntry {
        name: "legacy::inner::X".to_owned(),
        namespace_path: vec![b"legacy".to_vec(), b"inner".to_vec()],
        ..ent(key, stays, "")
    };
    let out = fold_one(
        vec![ent(d(M1), false, "M1"), inner(d(M2), false), inner(d(S3), true)],
        vec![
            opening(&["legacy"], 0, 200, vec![mem(20, 30, d(M1))], Vec::new()),
            opening(
                &["legacy", "inner"],
                40,
                80,
                vec![mem(43, 47, d(M2)), mem(50, 60, d(S3))],
                Vec::new(),
            ),
        ],
    );
    assert!(runs_at(&out, 0).is_empty());
    assert_eq!(runs_at(&out, 40), vec![run(50, 60, &[d(S3)])]);
    let k41 = kind41(&out).expect("kind 41");
    assert_eq!(k41.roots.len(), 1);
    assert_eq!(k41.roots[0].open_offset, 0);
    assert_eq!(k41.roots[0].blocks, vec![40]);
    assert_eq!(k41.roots[0].movers, vec![d(M1), d(M2)]);
}

/// WP-932. `legacy { M1 <between> namespace a { namespace b { S1 } <in a> } <after> S2 }`.
/// Of each program the runs of the root, of `a` and of `b`.
#[test]
fn a_nested_opening_that_only_stays_is_one_run_of_the_opening_around_it() {
    use BarrierKind::{ConditionalEnvelope, Directive, Include, MacroExpansion};
    let at = |key, stays, path: &[&str]| OwnershipEntry {
        namespace_path: path.iter().map(|p| p.as_bytes().to_vec()).collect(),
        ..ent(key, stays, "X")
    };
    let b_path = ["legacy", "a", "b"];
    let runs = |edit: &dyn Fn(&mut [NamespaceOpening; 3])| {
        let mut openings = [
            opening(&["legacy"], 0, 200, vec![mem(5, 9, d(M1)), mem(90, 99, d(S2))], Vec::new()),
            opening(&b_path[..2], 20, 80, Vec::new(), Vec::new()),
            opening(&b_path, 30, 60, vec![mem(40, 50, d(S1))], Vec::new()),
        ];
        edit(&mut openings);
        // An entity has an entry where a member declares it.
        let declared = |key| openings.iter().flat_map(|o| &o.members).any(|m| m.key == key);
        let mut ents = vec![
            at(d(M1), false, &b_path[..1]),
            at(d(M2), false, &b_path[..2]),
            at(d(S1), true, &b_path),
            at(d(S2), true, &b_path[..1]),
        ];
        ents.retain(|entry| declared(entry.key));
        let out = fold_one(ents, openings.to_vec());
        let blocks: Vec<u64> = kind41(&out).map_or(Vec::new(), |rows| rows.roots[0].blocks.clone());
        let found = [0, 20, 30].map(|open| runs_at(&out, open));
        let with_runs = [0, 20, 30].into_iter().zip(&found).filter(|(_, runs)| !runs.is_empty());
        assert_eq!(blocks, with_runs.map(|(open, _)| open).collect::<Vec<_>>());
        found
    };
    let one = |lo, hi| vec![run(lo, hi, &[d(S1)])];
    let last = || run(90, 99, &[d(S2)]);
    let split = |inner: StayerRun| vec![inner, last()];
    let whole = || split(run(20, 80, &[d(S1)]));

    // Both openings go with the stayer, and the next stayer follows in the same run.
    assert_eq!(runs(&|_| ()), [vec![run(20, 99, &[d(S1), d(S2)])], vec![], vec![]]);
    // Anything between the two ends the run, a directive too.
    for kind in [Directive, Include, MacroExpansion] {
        for (lo, hi) in [(82, 88), (84, 84), (80, 80)] {
            let found = runs(&|o| o[0].barriers.push(bar(lo, hi, kind)));
            assert_eq!(found, [whole(), vec![], vec![]], "{kind:?} {lo}..{hi}");
        }
    }
    // A row of `a` beside `b` keeps the cuts in `a`: a mover, a directive, an empty opening.
    let beside = [vec![last()], one(30, 60), vec![]];
    assert_eq!(runs(&|o| o[1].members.push(mem(65, 75, d(M2)))), beside);
    for kind in [Directive, Include, MacroExpansion] {
        assert_eq!(runs(&|o| o[1].barriers.push(bar(65, 75, kind))), beside, "{kind:?}");
    }
    // A row of `b` beside the stayer keeps the cuts in `b`.
    let inside = [vec![last()], vec![], one(40, 50)];
    for kind in [Directive, Include] {
        assert_eq!(runs(&|o| o[2].barriers.push(bar(52, 58, kind))), inside, "{kind:?}");
    }
    // An envelope says where a cut can be, and holds no text of its own.
    let found = runs(&|o| o[2].barriers.push(bar(35, 55, ConditionalEnvelope)));
    assert_eq!(found, [vec![run(20, 99, &[d(S1), d(S2)])], vec![], vec![]]);
    // A macro writes a part of `a`, or its braces.
    let macro_text = runs(&|o| o[0].barriers.push(bar(20, 25, MacroExpansion)));
    assert_eq!(macro_text, beside);
}

/// WP-932. An entry of `path` for `key`.
fn ent_in(path: &[&str], key: u8, stays: bool) -> OwnershipEntry {
    OwnershipEntry {
        namespace_path: path.iter().map(|p| p.as_bytes().to_vec()).collect(),
        ..ent(d(key), stays, "X")
    }
}

/// WP-932. A run that is an envelope stays its own beside a released opening: the map
/// binds its cuts to the directives of the envelope.
#[test]
fn a_released_opening_does_not_join_an_envelope_run() {
    use BarrierKind::{MacroEnvelope, MacroExpansion};
    let own = |after: u64| {
        // The envelope after the opening, and before it.
        let (nested, inner, envelope, text, last) = if after == 0 {
            ((20, 80), (40, 50), (82, 100), (88, 100), (90, 99))
        } else {
            ((40, 100), (60, 70), (20, 38), (26, 38), (28, 37))
        };
        let openings = vec![
            opening(
                &["legacy"],
                0,
                200,
                vec![mem(5, 9, d(M1)), mem(last.0, last.1, d(S2))],
                vec![
                    bar(envelope.0, envelope.1, MacroEnvelope),
                    bar(text.0, text.1, MacroExpansion),
                ],
            ),
            opening(
                &["legacy", "a"],
                nested.0,
                nested.1,
                vec![mem(inner.0, inner.1, d(S1))],
                Vec::new(),
            ),
        ];
        let ents = vec![
            ent_in(&["legacy"], M1, false),
            ent_in(&["legacy", "a"], S1, true),
            ent_in(&["legacy"], S2, true),
        ];
        runs_at(&fold_one(ents, openings), 0)
    };
    assert_eq!(own(0), [run(20, 80, &[d(S1)]), run(82, 100, &[d(S2)])]);
    assert_eq!(own(1), [run(20, 38, &[d(S2)]), run(40, 100, &[d(S1)])]);
}

/// WP-932. An envelope run can hold an unnamed unit (a using-directive). When its opening
/// is released, the unit stays by the run of the opening around it.
#[test]
fn an_unnamed_unit_in_a_released_opening_stays() {
    use BarrierKind::{MacroEnvelope, MacroExpansion};
    let directive = |lo, hi| UnnamedUnit {
        lo,
        hi,
        key: d(M2),
        flags: UnnamedUnit::USING_DIRECTIVE,
        scope: None,
    };
    // The directive in the envelope beside the stayer, and behind it.
    for (at, runs, stays) in [
        ((56, 60), [vec![run(20, 80, &[d(S1)])], vec![]], true),
        ((72, 76), [vec![], vec![run(30, 70, &[d(S1)])]], false),
    ] {
        let mut nested = opening(
            &["legacy", "a"],
            20,
            80,
            vec![mem(40, 50, d(S1))],
            vec![bar(30, 70, MacroEnvelope), bar(38, 64, MacroExpansion)],
        );
        nested.unnamed.push(directive(at.0, at.1));
        let out = fold_one(
            vec![ent_in(&["legacy"], M1, false), ent_in(&["legacy", "a"], S1, true)],
            vec![opening(&["legacy"], 0, 200, vec![mem(5, 9, d(M1))], Vec::new()), nested],
        );
        assert_eq!([runs_at(&out, 0), runs_at(&out, 20)], runs, "{at:?}");
        assert_eq!(out.stay_set.contains(&d(M2)), stays, "{at:?}");
    }
}

/// WP-932. `legacy { M1; namespace v1 { S1 } namespace v1 { M2 } }`, where `v1` is inline.
/// The cuts stay in the opening that only stays, also if it is the one written without
/// `inline`, or one that names `v1` on the way to another namespace, or one around it.
#[test]
fn an_opening_of_an_inline_namespace_keeps_its_cuts() {
    let paths: [&[&str]; 3] = [&["legacy"], &["legacy", "v1"], &["legacy", "v1", "w"]];
    let runs = |inline: &[u64], outer_inline: bool, nested: bool| {
        let mut openings = vec![
            opening(paths[0], 0, 200, vec![mem(5, 9, d(M1))], Vec::new()),
            opening(paths[1 + usize::from(outer_inline)], 20, 80, Vec::new(), Vec::new()),
        ];
        let stayer = mem(40, 50, d(S1));
        if nested {
            openings.push(opening(paths[2], 30, 60, vec![stayer], Vec::new()));
        } else {
            openings[1].members.push(stayer);
        }
        for o in &mut openings {
            o.is_inline = inline.contains(&o.open_offset);
        }
        let mut read = reading(&openings);
        if outer_inline {
            // `namespace v1::w {`: the row of `v1`, before the one of `w`.
            read.paths.insert(1, vec![b"legacy".to_vec(), b"v1".to_vec()]);
            let roles = &mut read.instances[0].roles;
            let at = roles.iter().position(|r| r.open == 20).unwrap();
            roles[at].component = (1, 2);
            roles[at].path = 2;
            let outer = OpeningRole {
                component: (0, 2),
                path: 1,
                name: Some((18, 19)),
                inline: true,
                ..roles[at]
            };
            roles.insert(at, outer);
        }
        let path = paths[1 + usize::from(nested || outer_inline)];
        let mut ents = vec![ent_in(paths[0], M1, false), ent_in(path, S1, true)];
        ents.sort_by_key(|e| e.key);
        let mut store = BTreeMap::new();
        let rows = vec![
            OwnershipFact { entities: ents, local: Vec::new() }.into_row(),
            read.into_row(),
            MembersFact { outside: Vec::new(), openings: openings.clone() }.into_row(),
        ];
        let out = fold_rows(&mut store, rows);
        openings.iter().map(|o| runs_at(&out, o.open_offset)).collect::<Vec<_>>()
    };
    let one = |lo, hi| vec![run(lo, hi, &[d(S1)])];
    assert_eq!(runs(&[], false, false), [one(20, 80), vec![]]);
    assert_eq!(runs(&[20], false, false), [vec![], one(40, 50)]);
    assert_eq!(runs(&[], true, false), [vec![], one(40, 50)]);
    // One inside an inline one goes to it, and no further. An inline one inside keeps all.
    assert_eq!(runs(&[], false, true), [one(20, 80), vec![], vec![]]);
    assert_eq!(runs(&[20], false, true), [vec![], one(30, 60), vec![]]);
    assert_eq!(runs(&[30], false, true), [vec![], vec![], one(40, 50)]);
}

/// WP-932. `OPEN namespace a { M1 } }`, where a macro writes the head of the root. The cut
/// goes before `a`, unless its readings disagree about where it ends, or it is inline.
#[test]
fn the_first_cut_goes_around_an_opening_with_one_reading() {
    let cut = |closes: &[u64], inline: bool| {
        let mut store = BTreeMap::new();
        let mut shards = Vec::new();
        for (n, &close) in closes.iter().enumerate() {
            let mut root = opening(&["legacy"], 10, 200, Vec::new(), Vec::new());
            // The macro writes the name.
            root.owned_macro = true;
            let path = ["legacy", "a"];
            let mut nested = opening(&path, 20, close, vec![mem(30, 40, d(M1))], Vec::new());
            nested.is_inline = inline;
            let fate = MacroOpeningFate::Root { file: FILE.to_vec(), offset: 10 };
            let uses = BTreeSet::from([MacroOpeningUse { lo: 1, hi: 5, fate }]);
            let blob = put_beside(
                &mut store,
                vec![ent_in(&path, M1, false)],
                vec![root, nested],
                vec![MacroOpeningUse::fact_row(&uses)],
            );
            let observer = d(0x10 + u8::try_from(n).unwrap());
            shards.push((observer, Some(make_shard(observer, vec![blob]))));
        }
        let out = fold(&VecShards { items: shards }, &store, &NoFiles, &mut opts()).unwrap();
        assert!(refusals_at(&out, 10).is_empty(), "{:?}", refusals_at(&out, 10));
        let cuts = out.file_parts[FILE].extension(BASIS_FILE_EXT_MACRO_ROOT_CUTS).unwrap();
        MacroRootCuts::from_bytes(cuts).unwrap().into_cut(10).unwrap().first_mover
    };
    assert_eq!(cut(&[80], false), 20);
    assert_eq!(cut(&[80, 80], false), 20);
    assert_eq!(cut(&[80, 90], false), 30);
    assert_eq!(cut(&[80], true), 30);
}

/// WP-932. An opening that the source writes empty is a row: it moves, as before.
#[test]
fn an_empty_opening_is_no_part_of_a_run() {
    let path = ["legacy", "a", "none"];
    let ents = vec![
        ent(d(M1), false, "M1"),
        OwnershipEntry {
            namespace_path: vec![b"legacy".to_vec(), b"a".to_vec()],
            ..ent(d(S1), true, "S1")
        },
    ];
    let openings = vec![
        opening(&path[..1], 0, 200, vec![mem(5, 9, d(M1))], Vec::new()),
        opening(&path[..2], 20, 80, vec![mem(30, 40, d(S1))], Vec::new()),
        opening(&path, 50, 60, Vec::new(), Vec::new()),
    ];
    let out = fold_one(ents, openings);
    let found = [0, 20, 50].map(|open| runs_at(&out, open));
    assert_eq!(found, [vec![], vec![run(30, 40, &[d(S1)])], vec![]]);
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
