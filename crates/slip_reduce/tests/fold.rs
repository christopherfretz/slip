//! Fold engine tests, `basis_stale`, consulted-entry remapping, pluggable
//! `FoldRule` extensibility, and the cost-guide benchmark
//! (`spec/migrate.md` §4–§6, `docs/wp/WP-175.md`).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use slip_model::designator::{Designator, DesignatorHow, ScopeSeg};
use slip_model::hash::content_digest;
use slip_model::keys::{KeyKind, Name};
use slip_model::migrate::{
    BarrierKind, BasisLookup, BasisPartLoader, BlockDisposition, BlockRefusalKind, Consulted,
    DeclaredOnlyMember, DefinedFact, ExistingEntry, ExistingFact, FACT_KIND_MEMBERS,
    FACT_KIND_READING, FactBlob, FactRow, Facts, HoldClass, HoldRoute, HoldRow, LocalResident,
    LookupHoldsFact, MemberBarrier, MemberUnit, MembersFact, MigrateRule, NamespaceOpening,
    OdrUsed, OdrUsesFact, OpeningRole, OwnedRefsFact, OwnershipEntry, OwnershipFact, Policy,
    PolicyEntry, PolicyKind, PrimariesFact, PrimaryLink, ReadInstance, ReadingFact, RoleGap,
    RouteKind, StayReason, UnitRef, UnkeyedUnit, UsedDeclaredOnlyFact, local_unit_key,
};
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, FileRef, Outcome, Phase, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::fold::{
    BasisCheckOutcome, BasisStale, Derived, FailedMapSurveys, FileSource, FoldContext, FoldError,
    FoldOptions, FoldOutput, FoldRule, FrozenMapFailure, NoFiles, ObserverError, PinNames,
    PolicyBinding, PolicyMatch, PolicyTargetForm, S4Adl, Wraps, check_holds, check_ties, fold,
    observers_to_remap, verify_basis, verify_basis_with_prior, verify_basis_with_surveys,
};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn d_u64(n: u64) -> Digest {
    let mut bytes = [0u8; 32];
    bytes[24..32].copy_from_slice(&n.to_be_bytes());
    Digest(bytes)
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

fn make_shard_full(
    observer: Digest,
    phase: Phase,
    facts: Option<Facts>,
    consulted: Option<Consulted>,
) -> Vec<u8> {
    shard_value(observer, phase, facts, consulted).to_bytes()
}

fn shard_value(
    observer: Digest,
    phase: Phase,
    facts: Option<Facts>,
    consulted: Option<Consulted>,
) -> Shard {
    Shard {
        observer,
        phase,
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
        facts,
        consulted,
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
}

fn make_shard(observer: Digest, pp_complete: bool, mut blobs: Vec<Digest>) -> Vec<u8> {
    blobs.sort();
    blobs.dedup();
    make_shard_full(observer, Phase::Map, Some(Facts { rule: rule(), pp_complete, blobs }), None)
}

fn make_shard_consulted(
    observer: Digest,
    pp_complete: bool,
    mut blobs: Vec<Digest>,
    basis: Digest,
    mut keys: Vec<Digest>,
) -> Vec<u8> {
    blobs.sort();
    blobs.dedup();
    keys.sort();
    keys.dedup();
    make_shard_full(
        observer,
        Phase::Map,
        Some(Facts { rule: rule(), pp_complete, blobs }),
        Some(Consulted { basis, keys }),
    )
}

fn put_blob(store: &mut BTreeMap<Digest, Vec<u8>>, blob: &FactBlob) -> Digest {
    let blob = &with_reading(blob);
    let bytes = blob.to_bytes();
    let id = content_digest(&bytes);
    store.entry(id).or_insert(bytes);
    id
}

/// WP-193 K2/K3: `blob` with a `ReadingFact` when it records openings and has
/// none, as the extract writes one for every owned file it reads: one complete,
/// spelled role row per opening (an opening with no name range gets one at its
/// offset, [`named`]), one instance per distinct role at an offset.
fn with_reading(blob: &FactBlob) -> FactBlob {
    if blob.rows.iter().any(|r| r.kind == FACT_KIND_READING) {
        return blob.clone();
    }
    let Some(members) = blob.rows.iter().find(|r| r.kind == FACT_KIND_MEMBERS) else {
        return blob.clone();
    };
    let mut fact = MembersFact::from_bytes(&members.payload).expect("members row");
    for op in &mut fact.openings {
        *op = named(op.clone());
    }
    // Per offset, its distinct roles; instance `j` takes the `j`-th, or the only one.
    let mut by_offset: BTreeMap<u64, Vec<TRole>> = BTreeMap::new();
    for op in &fact.openings {
        let r = role_of(op);
        let v = by_offset.entry(op.open_offset).or_default();
        if !v.contains(&r) {
            v.push(r);
        }
    }
    let n = by_offset.values().map(Vec::len).max().unwrap_or(1);
    let insts = (0..n)
        .map(|j| TInst {
            opaque: false,
            skipped: Vec::new(),
            roles: by_offset.values().map(|v| v[j.min(v.len() - 1)].clone()).collect(),
        })
        .collect();
    let mut rows: Vec<FactRow> =
        blob.rows.iter().filter(|r| r.kind != FACT_KIND_MEMBERS).cloned().collect();
    rows.push(fact.into_row());
    rows.push(build_reading(&[], insts).into_row());
    rows.sort_by_key(|r| r.kind);
    FactBlob::new(blob.file.clone(), rows)
}

/// A test role row: the path, and the row (its `path` index is assigned by
/// [`build_reading`]). An empty path is a placeholder [`build_reading`] fills
/// from the blob's opening at the offset.
type TRole = (Vec<Vec<u8>>, OpeningRole);

/// A test reading instance ([`ReadInstance`] with [`TRole`]s).
#[derive(Clone)]
struct TInst {
    opaque: bool,
    skipped: Vec<(u64, u64)>,
    roles: Vec<TRole>,
}

/// `op` with a name range: its own, or one at its offset.
fn named(op: NamespaceOpening) -> NamespaceOpening {
    let name = op.name.or(Some((op.open_offset, op.open_offset + 1)));
    NamespaceOpening { name, ..op }
}

/// The complete, spelled role row the members writer writes for `op` (a single
/// component).
fn role_of(op: &NamespaceOpening) -> TRole {
    let op = named(op.clone());
    (
        op.namespace_path.clone(),
        OpeningRole {
            open: op.open_offset,
            component: (0, 1),
            path: 0,
            name: op.name,
            spelled: true,
            inline: op.is_inline,
            in_included_root: op.in_included_root,
            under_from: false,
            complete: None,
        },
    )
}

/// The `ReadingFact` of `insts`: placeholders filled from `openings` (the role
/// of the opening at the offset, or of a `legacy` one), the path table built.
fn build_reading(openings: &[NamespaceOpening], insts: Vec<TInst>) -> ReadingFact {
    let fill = |(p, r): TRole| -> TRole {
        if !p.is_empty() {
            return (p, r);
        }
        match openings.iter().find(|o| o.open_offset == r.open) {
            Some(op) => role_of(op),
            None => role_of(&NamespaceOpening {
                open_offset: r.open,
                ..opening_at(&["legacy"], r.open, r.open + 1, r.open + 2, &[], false)
            }),
        }
    };
    let insts: Vec<TInst> = insts
        .into_iter()
        .map(|i| TInst { roles: i.roles.into_iter().map(fill).collect(), ..i })
        .collect();
    let paths: Vec<Vec<Vec<u8>>> = insts
        .iter()
        .flat_map(|i| i.roles.iter().map(|(p, _)| p.clone()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let instances = insts
        .into_iter()
        .map(|i| {
            let mut roles: Vec<OpeningRole> = i
                .roles
                .into_iter()
                .map(|(p, r)| OpeningRole { path: paths.binary_search(&p).unwrap() as u64, ..r })
                .collect();
            roles.sort_unstable();
            ReadInstance { opaque: i.opaque, skipped: i.skipped, roles }
        })
        .collect();
    let rf = ReadingFact { paths, probed_only: false, instances };
    rf.validate().unwrap();
    rf
}

/// An ownership that owns nothing: no input needs a reading, while synthetic `/` paths are listed.
fn no_owned() -> slip_model::transform::Ownership {
    slip_model::transform::Ownership {
        owned: Vec::new(),
        readonly: vec![b"/".to_vec()],
        rebuilt: Vec::new(),
    }
}

/// Builds a synthetic `MembersFact` row recording each key in `keys` in its own
/// single-member opening (so each opening is `AllMovers` or `AllStayers`, never
/// `Mixed`, satisfying the WA3 `unit_unknown` guard without needing source bytes).
fn members_row(keys: &[Digest]) -> FactRow {
    let openings = keys
        .iter()
        .enumerate()
        .map(|(i, &key)| {
            let base = (i as u64) * 10;
            NamespaceOpening {
                macro_placements: Vec::new(),
                namespace_path: vec![b"legacy".to_vec()],
                is_inline: false,
                owned_macro: false,
                open_offset: base,
                body_lo: base + 1,
                body_hi: base + 8,
                close_offset: base + 9,
                name: None,
                members: vec![MemberUnit { lo: base + 2, hi: base + 7, key }],
                barriers: Vec::new(),
                has_skipped_group: false,
                in_included_root: false,
                unkeyed: Vec::new(),
                unnamed: Vec::new(),
            }
        })
        .collect();
    MembersFact { openings, outside: Vec::new() }.into_row()
}

// ---------------------------------------------------------------------------
// WP-175 named test: `fold-fixed-point-three-steps`

#[test]
fn fold_fixed_point_three_steps() {
    // Chain: A (S1 dep) <- B <- C <- D (3 S7 propagation steps after initial seed).
    let (a, b, c, e) = (d(1), d(2), d(3), d(4));
    let mut store = BTreeMap::new();
    let blob_id = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/chain.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: a,
                            kind: KeyKind::ClassTemplate,
                            dependency: true,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::A".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: b,
                            kind: KeyKind::PartialSpecialisation,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::B".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: c,
                            kind: KeyKind::Specialisation,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::C".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: e,
                            kind: KeyKind::DeductionGuide,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::D".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[a, b, c, e]),
                PrimariesFact {
                    links: vec![
                        PrimaryLink { dependent: b, primary: a },
                        PrimaryLink { dependent: c, primary: b },
                        PrimaryLink { dependent: e, primary: c },
                    ],
                }
                .into_row(),
            ],
        ),
    );
    let shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob_id])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();

    assert!(out.stay_set.contains(&a));
    assert_eq!(out.stay_set.get(&b), Some(&[StayReason::S7Primary][..]));
    assert_eq!(out.stay_set.get(&c), Some(&[StayReason::S7Primary][..]));
    assert_eq!(out.stay_set.get(&e), Some(&[StayReason::S7Primary][..]));
    // 3 iterations added B, C, D; 4th iteration converged with no changes.
    assert!(out.fixed_point_steps >= 4, "expected >= 4 steps, got {}", out.fixed_point_steps);
}

#[test]
fn wp304_physical_friend_links_share_closure_with_ordinary_links() {
    let (class, friend, target) = (d(1), d(2), d(3));
    let mut store = BTreeMap::new();
    let physical = PrimariesFact { links: vec![PrimaryLink { dependent: friend, primary: class }] };
    let class_blob = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/class.h".to_vec(),
            vec![
                members_row(&[class, friend]),
                physical.into_row(),
                physical.into_physical_friends_row(),
            ],
        ),
    );
    let reverse = PrimariesFact { links: vec![PrimaryLink { dependent: class, primary: friend }] };
    let other_view = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/other.cpp".to_vec(),
            vec![
                members_row(&[target]),
                PrimariesFact {
                    links: vec![
                        reverse.links[0],
                        PrimaryLink { dependent: target, primary: friend },
                    ],
                }
                .into_row(),
                reverse.into_physical_friends_row(),
            ],
        ),
    );
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![class_blob]))),
            (d(0x11), Some(make_shard(d(0x11), true, vec![other_view]))),
        ],
    };

    for (seed, physical_stayer, semantic_stayer, neighbour) in
        [(class, friend, target, class), (target, class, friend, friend)]
    {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.pins = vec![seed];
        let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
        assert_eq!(out.stay_set.get(&seed), Some(&[StayReason::S6Pin][..]));
        assert_eq!(out.stay_set.get(&physical_stayer), Some(&[StayReason::PhysicalFriend][..]));
        assert_eq!(out.stay_set.get(&semantic_stayer), Some(&[StayReason::S7Primary][..]));
        let why = out.stay_why.iter().find(|why| why.key == physical_stayer).unwrap();
        assert_eq!(why.rule, Some(StayReason::PhysicalFriend));
        assert_eq!(why.arm, "physical_friend");
        assert_eq!(why.via, [(neighbour, String::new())]);
        assert_eq!(out.physical_friend_links, 1);
        assert_eq!(
            out.counters
                .iter()
                .find(|c| c.name == "m4.fold.physical_friend_links")
                .map(|c| c.value),
            Some(1)
        );
    }
}

#[test]
fn wp304_physical_friend_annotation_requires_the_link_in_the_same_blob() {
    let mut store = BTreeMap::new();
    let physical = PrimariesFact { links: vec![PrimaryLink { dependent: d(2), primary: d(1) }] };
    let annotation = put_blob(
        &mut store,
        &FactBlob::new(b"/src/friend.h".to_vec(), vec![physical.into_physical_friends_row()]),
    );
    let primary =
        put_blob(&mut store, &FactBlob::new(b"/src/class.h".to_vec(), vec![physical.into_row()]));
    let shards = VecShards {
        items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![annotation, primary])))],
    };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    let err = fold(&shards, &store, &NoFiles, &mut opts).unwrap_err();
    assert!(matches!(
        err,
        FoldError::BadBlob { blob, detail }
        if blob == annotation && detail.contains("is missing from this blob's primaries row")
    ));
}

// ---------------------------------------------------------------------------
// WP-175 named test: `basis-digest-stable-under-observer-order`

#[allow(clippy::too_many_lines, reason = "two literal observer blobs, written out")]
#[test]
fn basis_digest_stable_under_observer_order() {
    let mut store = BTreeMap::new();
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/one.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::One".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 40,
                        close_offset: 41,
                        name: None,
                        members: vec![MemberUnit { lo: 20, hi: 35, key: d(1) }],
                        barriers: Vec::new(),
                        has_skipped_group: false,
                        in_included_root: false,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let b2 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/dep/two.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: true,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::One".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[d(1)]),
            ],
        ),
    );
    let b3 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/three.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(2),
                        kind: KeyKind::Class,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::Two".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[d(2)]),
            ],
        ),
    );

    let s1 = (d(0x11), Some(make_shard(d(0x11), true, vec![b1])));
    let s2 = (d(0x22), Some(make_shard(d(0x22), true, vec![b1, b2])));
    let s3 = (d(0x33), Some(make_shard(d(0x33), true, vec![b3])));

    let perms = [
        vec![s1.clone(), s2.clone(), s3.clone()],
        vec![s3.clone(), s1.clone(), s2.clone()],
        vec![s2.clone(), s3.clone(), s1.clone()],
        vec![s3, s2, s1],
    ];
    let mut first_digest = None;
    let mut first_bytes = None;
    for items in perms {
        let shards = VecShards { items };
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
        let bytes = out.basis.to_bytes();
        match first_digest {
            None => {
                first_digest = Some(out.root_digest);
                first_bytes = Some(bytes);
            }
            Some(ref exp) => {
                assert_eq!(&out.root_digest, exp);
                assert_eq!(bytes, *first_bytes.as_ref().unwrap());
            }
        }
    }
}

// ---------------------------------------------------------------------------
// WP-175 named tests: `basis-stale-content`, `basis-stale-observer-missing`,
// `basis-stale-preprocessing-incomplete`

#[test]
fn basis_stale_content() {
    let mut store = BTreeMap::new();
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[d(1)]),
            ],
        ),
    );
    let shards1 = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1])))] };
    let out1 = fold(
        &shards1,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();

    // Fresh check succeeds when shard carries matching section 41 (`consulted.basis`).
    let shards1_plan = VecShards {
        items: vec![(
            d(0x10),
            Some(make_shard_consulted(d(0x10), true, vec![b1], out1.root_digest, Vec::new())),
        )],
    };
    let ok = verify_basis(
        &out1.basis,
        &out1.parts_bytes,
        &shards1_plan,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(matches!(ok, BasisCheckOutcome::Fresh(_)));

    // Now one fact changes: A becomes a dependency entity.
    let b2 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: true,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[d(1)]),
            ],
        ),
    );
    let shards2 = VecShards {
        items: vec![(
            d(0x10),
            Some(make_shard_consulted(d(0x10), true, vec![b2], out1.root_digest, Vec::new())),
        )],
    };
    let res = verify_basis(
        &out1.basis,
        &out1.parts_bytes,
        &shards2,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    match res {
        BasisCheckOutcome::Stale(stale @ BasisStale::ContentDiffers { .. }) => {
            let msg = stale.to_string();
            assert!(msg.starts_with("basis_stale: "), "{msg}");
            assert!(msg.contains("stay_set"), "{msg}");
        }
        other => panic!("expected ContentDiffers stale, got {other:?}"),
    }
}

#[test]
fn wp334_failed_map_falls_back_to_survey_but_success_still_needs_consulted() {
    let good = d(0x10);
    let failed = d(0x20);
    let survey = |id| {
        let mut shard = Shard::from_bytes(&make_shard(id, true, vec![])).unwrap();
        shard.round = 0;
        shard.to_bytes()
    };
    let surveys =
        VecShards { items: vec![(good, Some(survey(good))), (failed, Some(survey(failed)))] };
    let blobs = BTreeMap::new();
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    let basis = fold(&surveys, &blobs, &NoFiles, &mut opts).unwrap();
    let failed = BTreeSet::from([failed]);
    let check = |planned: &VecShards, opts: &mut FoldOptions| {
        verify_basis_with_surveys(
            &basis.basis,
            &basis.parts_bytes,
            planned,
            FailedMapSurveys { shards: &surveys, round: 0, failed: &failed },
            &blobs,
            opts,
        )
        .unwrap()
    };
    let mut planned =
        VecShards { items: vec![(good, Some(make_shard(good, true, vec![]))), (d(0x20), None)] };
    assert!(matches!(
        check(&planned, &mut opts),
        BasisCheckOutcome::Stale(BasisStale::ConsultedMissing { observer }) if observer == good
    ));
    planned.items[0].1 = Some(make_shard_consulted(good, true, vec![], basis.root_digest, vec![]));
    assert!(matches!(check(&planned, &mut opts), BasisCheckOutcome::Fresh(_)));
}

#[test]
fn basis_stale_observer_missing() {
    let mut store = BTreeMap::new();
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[d(1)]),
            ],
        ),
    );
    let shards_both = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b1]))),
        ],
    };
    let out = fold(
        &shards_both,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();

    // Missing observer in round (either dropped from plan or shard None) MUST NOT fold as "saw nothing".
    let shards_one =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1])))] };
    let res = verify_basis(
        &out.basis,
        &out.parts_bytes,
        &shards_one,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(res_stale(res), BasisStale::ObserverMissing { observer: d(0x20) });

    // Also direct `fold` with `None` shard rejects with `MissingObserver`.
    let shards_missing = VecShards {
        items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1]))), (d(0x20), None)],
    };
    assert!(matches!(
        fold(&shards_missing, &store, &NoFiles, &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired)),
        Err(FoldError::MissingObserver { observer, .. }) if observer == d(0x20)
    ));
}

#[test]
fn basis_stale_preprocessing_incomplete() {
    let mut store = BTreeMap::new();
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[d(1)]),
            ],
        ),
    );
    let shards_ok = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1])))] };
    let out = fold(
        &shards_ok,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();

    let shards_inc =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), false, vec![b1])))] };
    let res = verify_basis(
        &out.basis,
        &out.parts_bytes,
        &shards_inc,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(res_stale(res), BasisStale::PreprocessingIncomplete { observer: d(0x10) });
}

/// WP-235 N-6 permanent regression test: `verify_basis_with_prior` opens every
/// shard in pass 1 and must report `work.shard_opens == n` on `Fresh` (never 0).
#[test]
fn verify_basis_fresh_reports_exact_shard_opens() {
    let mut store: BTreeMap<Digest, Vec<u8>> = BTreeMap::new();
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: true,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                        rebuilt_opening: false,
                    }],
                    local: Vec::new(),
                }
                .into_row(),
            ],
        ),
    );
    let b2 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/b.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(2),
                        kind: KeyKind::Class,
                        dependency: true,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::B".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                        rebuilt_opening: false,
                    }],
                    local: Vec::new(),
                }
                .into_row(),
            ],
        ),
    );
    let n = 3usize;
    let obs_ids = [d(0x21), d(0x22), d(0x23)];
    let shards_r0 = VecShards {
        items: obs_ids.iter().map(|&id| (id, Some(make_shard(id, true, vec![b1, b2])))).collect(),
    };
    let out0 = fold(
        &shards_r0,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .expect("initial fold succeeds");
    assert_eq!(out0.work.shard_opens, n as u64);

    let shards_r1 = VecShards {
        items: obs_ids
            .iter()
            .map(|&id| {
                (id, Some(make_shard_consulted(id, true, vec![b1, b2], out0.root_digest, vec![])))
            })
            .collect(),
    };
    let outcome = verify_basis(
        &out0.basis,
        &out0.parts_bytes,
        &shards_r1,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .expect("verify_basis succeeds");
    match outcome {
        BasisCheckOutcome::Fresh(fresh) => {
            assert_eq!(
                fresh.work.shard_opens, n as u64,
                "verify_basis_with_prior must count all {n} opened shards"
            );
            assert_eq!(fresh.work.blob_decodes, 2, "2 distinct blobs decoded once each");
            assert!(fresh.work.row_visits > 0);
        }
        BasisCheckOutcome::Stale(s) => panic!("expected Fresh, got Stale({s:?})"),
    }
}

fn res_stale(outcome: BasisCheckOutcome) -> BasisStale {
    match outcome {
        BasisCheckOutcome::Stale(s) => s,
        BasisCheckOutcome::Fresh(_) => panic!("expected BasisCheckOutcome::Stale"),
    }
}

// ---------------------------------------------------------------------------
// WP-175 named test: `consulted-negative-lookup-remaps`

#[test]
fn consulted_negative_lookup_remaps() {
    let mut store = BTreeMap::new();
    let (k1, k2) = (d(1), d(2));
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k1,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::K1".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k2,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::K2".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k1, k2]),
            ],
        ),
    );
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b1]))),
        ],
    };
    let old = fold(
        &shards,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();

    // Observer 0x10 queries K1 (negative lookup: not in stay set!).
    let mut l1 = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert!(!l1.is_stay(&k1).unwrap());
    let c1 = l1.into_consulted();

    // Observer 0x20 queries ONLY K2 (negative lookup: not in stay set).
    let mut l2 = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert!(!l2.is_stay(&k2).unwrap());
    let c2 = l2.into_consulted();

    // Round 2: policy adds `stay legacy::K1`.
    let mut opts2 = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts2.policy = Policy::parse("stay legacy::K1\n").unwrap();
    let new = fold(&shards, &store, &NoFiles, &mut opts2).unwrap();

    let to_remap = observers_to_remap(
        &old.basis,
        &old.parts_bytes,
        &new.basis,
        &new.parts_bytes,
        &[(d(0x10), c1), (d(0x20), c2)],
    )
    .unwrap();
    // Only observer 0x10 (which made the negative lookup on K1) must remap; 0x20 does NOT!
    assert_eq!(to_remap, vec![d(0x10)]);
}

// ---------------------------------------------------------------------------
// Blob named by anything other than its content digest is rejected

#[test]
fn fold_rejects_blob_not_named_by_content() {
    let blob = FactBlob::new(
        b"/src/a.h".to_vec(),
        vec![
            OwnershipFact {
                entities: vec![OwnershipEntry {
                    key: d(1),
                    kind: KeyKind::Class,
                    dependency: false,
                    rebuilt_opening: false,
                    is_unit: true,
                    unit: None,
                    designator: None,
                    designator_known: true,
                    name: "legacy::A".to_owned(),
                    namespace_path: vec![b"legacy".to_vec()],
                }],
                local: Vec::new(),
            }
            .into_row(),
        ],
    );
    let wrong_id = d(0xEE);
    let mut store = BTreeMap::new();
    store.insert(wrong_id, blob.to_bytes());
    let shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![wrong_id])))] };
    let err = fold(
        &shards,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap_err();
    assert!(matches!(err, FoldError::BadBlob { blob, .. } if blob == wrong_id), "{err}");
}

/// WP-394 (`spec/migrate.md` §4.6, `to_parent`): a multi-component `--from`
/// renames its last component in place, so `--to` must keep the parent of
/// `--from` and add one component. Another parent, the parent alone or a
/// shorter path is an input error of the fold before any shard is read (the one
/// shard here is missing, so reading it would fail `MissingObserver`). A rule
/// with another parent and a long tail is `to_parent`, not `to_tail`; the same
/// parent with a long tail stays `to_tail`; a root `--from` has no parent to
/// keep; and a valid nested rule reads the shards.
#[test]
fn wp394_to_parent_is_refused_at_the_rule_before_any_shard() {
    let shards = VecShards { items: vec![(d(0x10), None)] };
    let run = |from: &str, to: &str| {
        let r = MigrateRule::parse(from, to).unwrap();
        let mut opts = FoldOptions::new(r, no_owned(), Wraps::Wired, Derived::Unwired);
        fold(&shards, &BTreeMap::new(), &NoFiles, &mut opts).unwrap_err()
    };
    for (to, parent, written) in [
        ("other::acme", "outer", "other::acme"),
        ("acme", "outer", "acme"),
        ("outer", "outer", "outer"),
        ("other::acme::v2", "outer", "other::acme::v2"),
    ] {
        let err = run("outer::legacy", to);
        assert!(
            matches!(&err, FoldError::ToParent { parent: p, to: t } if p == parent && t == written),
            "{to}: {err:?}"
        );
        assert_eq!(
            err.to_string(),
            format!(
                "fold: to_parent: `--to` `{written}` is not under `{parent}`, the parent of \
                 `--from`; a multi-component `--from` renames its last component in place, so \
                 `--to` is `{parent}::<name>`"
            )
        );
    }
    let err = run("a::b::legacy", "a::acme");
    assert!(matches!(&err, FoldError::ToParent { parent, .. } if parent == "a::b"), "{err:?}");
    let err = run("a::b::legacy", "a::c::acme");
    assert!(matches!(&err, FoldError::ToParent { to, .. } if to == "a::c::acme"), "{err:?}");
    let err = run("outer::legacy", "outer::acme::v2");
    assert!(matches!(&err, FoldError::ToTail { tail } if tail == "acme::v2"), "{err:?}");
    for (from, to) in
        [("outer::legacy", "outer::acme"), ("a::b::legacy", "a::b::acme"), ("legacy", "acme")]
    {
        let err = run(from, to);
        assert!(matches!(err, FoldError::MissingObserver { .. }), "{from} => {to}: {err:?}");
    }
}

// ---------------------------------------------------------------------------
// Pluggable FoldRule extensibility (WP-175 decision 3 & 4: no engine edits, no version bump)

const KIND_CUSTOM_COLLISION: u64 = 8;

struct CustomCollisionRule {
    colliding: BTreeSet<Digest>,
}
impl FoldRule for CustomCollisionRule {
    fn name(&self) -> &'static str {
        "custom-collision"
    }
    fn fact_kinds(&self) -> &[u64] {
        &[KIND_CUSTOM_COLLISION]
    }
    fn ingest(
        &mut self,
        _file: &[u8],
        _kind: u64,
        payload: &[u8],
        _multiplicity: u64,
    ) -> Result<(), String> {
        let mut dec = Decoder::new(payload);
        let k = dec.digest().map_err(|e| e.to_string())?;
        dec.finish().map_err(|e| e.to_string())?;
        self.colliding.insert(k);
        Ok(())
    }
    fn step_stay(&mut self, _ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
        Ok(self.colliding.iter().map(|&k| (k, StayReason::S5Collision)).collect())
    }
    fn finish_file(
        &mut self,
        _file: &[u8],
        _ctx: &FoldContext<'_>,
    ) -> Result<Vec<FactRow>, String> {
        Ok(vec![FactRow { kind: KIND_CUSTOM_COLLISION, payload: b"checked".to_vec() }])
    }
    fn finish_root(&mut self, _ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        Ok(vec![FactRow { kind: KIND_CUSTOM_COLLISION, payload: b"root-checked".to_vec() }])
    }
}

#[test]
fn pluggable_fold_rule_custom_fact_kind() {
    let mut enc = Encoder::new();
    enc.digest(&d(1));
    let mut store = BTreeMap::new();
    let blob_id = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[d(1)]),
                FactRow { kind: KIND_CUSTOM_COLLISION, payload: enc.into_bytes() },
            ],
        ),
    );
    let shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob_id])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.rules.push(Box::new(CustomCollisionRule { colliding: BTreeSet::new() }));
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();

    assert_eq!(out.stay_set.get(&d(1)), Some(&[StayReason::S5Collision][..]));
    let fp = out.file_parts.get(b"/src/a.h".as_slice()).unwrap();
    assert_eq!(fp.extension(KIND_CUSTOM_COLLISION), Some(b"checked".as_slice()));
    assert_eq!(out.basis.extension(KIND_CUSTOM_COLLISION), Some(b"root-checked".as_slice()));
}

// ---------------------------------------------------------------------------
// Cost-guide benchmark (WP-175 Cost guide):
// 2,400 synthetic shards sharing 3,000 file blobs folded under 60 s and 2 GB,
// and BasisLookup loads ONLY the FileBasisParts of the files a map job reads.

const COST_NUM_SHARDS: usize = 2_400;
const COST_NUM_BLOBS: usize = 3_000;
const COST_BLOBS_PER_SHARD: usize = 25;

struct SyntheticShards {
    blob_ids: Vec<Digest>,
}
impl Shards for SyntheticShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        let obs = self.observer(index);
        let mut refs = Vec::with_capacity(COST_BLOBS_PER_SHARD);
        for j in 0..COST_BLOBS_PER_SHARD {
            refs.push(self.blob_ids[(index * 7 + j * 113) % COST_NUM_BLOBS]);
        }
        Ok(Some(make_shard(obs, true, refs)))
    }
    fn len(&self) -> usize {
        COST_NUM_SHARDS
    }
    fn observer(&self, index: usize) -> Digest {
        d_u64(0x1000_0000 + index as u64)
    }
}

struct TrackedLoader<'a> {
    parts: &'a BTreeMap<Digest, Vec<u8>>,
    calls: RefCell<Vec<Digest>>,
}
impl BasisPartLoader for TrackedLoader<'_> {
    fn load_part(&self, digest: &Digest) -> Result<Vec<u8>, String> {
        self.calls.borrow_mut().push(*digest);
        self.parts.load_part(digest)
    }
}

struct CountingSyntheticFiles {
    reads: std::sync::atomic::AtomicUsize,
}

impl FileSource for CountingSyntheticFiles {
    fn read_file(&self, _path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(Some(vec![b' '; 100]))
    }
}

/// Reads current process peak RSS (`VmHWM`) in KiB from `/proc/self/status` on Linux.
fn peak_rss_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let num = rest.split_whitespace().next()?;
            return num.parse::<u64>().ok();
        }
    }
    None
}

/// Thread on-CPU ticks (`utime + stime`) from `/proc/thread-self/stat` (Linux,
/// `CLK_TCK = 100` Hz -> 10 ms/tick; zero `unsafe`). Immune to wall-clock
/// host preemption and sibling test threads (WP-235 MF-3).
fn thread_cpu_ticks() -> Option<u64> {
    let stat = std::fs::read_to_string("/proc/thread-self/stat").ok()?;
    let rest = stat.rsplit_once(") ")?.1;
    let mut fields = rest.split_whitespace();
    let utime: u64 = fields.nth(11)?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    Some(utime.saturating_add(stime))
}

#[test]
#[allow(clippy::too_many_lines, reason = "one cost scenario, built and checked in order")]
fn cost_guide_2400_shards_3000_blobs_and_lazy_part_loading() {
    let mut store: BTreeMap<Digest, Vec<u8>> = BTreeMap::new();
    let mut blob_ids: Vec<Digest> = Vec::with_capacity(COST_NUM_BLOBS);

    for b in 0..COST_NUM_BLOBS {
        let file = format!("/repo/include/mod_{}/file_{b}.h", b % 60).into_bytes();
        let k_move = d_u64((b as u64) * 2 + 1);
        let k_stay = d_u64((b as u64) * 2 + 2);
        let blob = FactBlob::new(
            file,
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k_move,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: format!("legacy::Move_{b}"),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k_stay,
                            kind: KeyKind::Class,
                            dependency: b % 10 == 0,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: format!("legacy::Stay_{b}"),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 80,
                        close_offset: 81,
                        name: None,
                        members: vec![
                            MemberUnit { lo: 20, hi: 45, key: k_move },
                            MemberUnit { lo: 50, hi: 75, key: k_stay },
                        ],
                        barriers: Vec::new(),
                        has_skipped_group: false,
                        in_included_root: false,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        );
        blob_ids.push(put_blob(&mut store, &blob));
    }

    let shards = SyntheticShards { blob_ids };
    let syn_files = CountingSyntheticFiles { reads: std::sync::atomic::AtomicUsize::new(0) };
    let cpu0 = thread_cpu_ticks();
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    let out = fold(&shards, &store, &syn_files, &mut opts).unwrap();
    let cpu_ticks = cpu0.zip(thread_cpu_ticks()).map(|(a, b)| b.saturating_sub(a));

    assert_eq!(out.basis.observers.len(), COST_NUM_SHARDS);
    assert_eq!(out.distinct_blobs, COST_NUM_BLOBS as u64);
    assert_eq!(out.total_blob_refs, (COST_NUM_SHARDS * COST_BLOBS_PER_SHARD) as u64);
    assert_eq!(out.file_parts.len(), COST_NUM_BLOBS);
    // Exact work counters (WP-235): each shard opened once, each distinct blob
    // decoded once (never per shard reference), linear row visits, bounded
    // fixed-point iterations.
    assert_eq!(out.work.shard_opens, COST_NUM_SHARDS as u64, "each shard must be opened once");
    assert_eq!(
        out.work.blob_decodes, COST_NUM_BLOBS as u64,
        "each distinct blob must be decoded once (not {} total_blob_refs)",
        out.total_blob_refs
    );
    assert_eq!(
        out.work.row_visits,
        (COST_NUM_BLOBS * 3) as u64,
        "each distinct blob has 3 rows (ownership + members + reading)"
    );
    assert!(
        out.fixed_point_steps <= 10,
        "fixed-point took {} steps (expected <= 10)",
        out.fixed_point_steps
    );
    // Thread on-CPU backstop (6,000 ticks = 60s CPU at 100 Hz; unloaded is
    // ~20-80 ticks, giving > 75x margin and zero dependence on host preemption
    // or sibling threads).
    if let Some(ticks) = cpu_ticks {
        assert!(
            ticks < 6_000,
            "cost guide violated: fold consumed {ticks} thread on-CPU ticks (~{}.{:02}s CPU >= 60s)",
            ticks / 100,
            ticks % 100
        );
    }
    // Count mixed vs all-movers blocks (every 10th blob has a dependency stayer).
    let mixed_count = out
        .file_parts
        .values()
        .filter(|fp| fp.blocks[0].disposition == BlockDisposition::Mixed)
        .count();
    assert_eq!(mixed_count, COST_NUM_BLOBS / 10);
    // WP-300 (design 194r §2.3): the fold reads no file, mixed or not.
    assert_eq!(syn_files.reads.load(std::sync::atomic::Ordering::Relaxed), 0);

    // Measure peak RSS directly via `/proc/self/status` VmHWM (must be < 2 GiB).
    let peak_mib = peak_rss_kib().map(|kib| {
        assert!(kib < 2 * 1024 * 1024, "peak RSS exceeded 2 GiB: {kib} KiB");
        f64::from(u32::try_from(kib).expect("peak RSS KiB fits u32")) / 1024.0
    });

    // Verify BasisLookup loads ONLY the FileBasisParts of the 3 files this map job reads
    // (out of 3,000 file parts!).
    let loader = TrackedLoader { parts: &out.parts_bytes, calls: RefCell::new(Vec::new()) };
    let mut lookup = BasisLookup::new(&out.basis, &loader);
    let read_files = [
        b"/repo/include/mod_0/file_0.h".as_slice(),
        b"/repo/include/mod_5/file_5.h".as_slice(),
        b"/repo/include/mod_10/file_10.h".as_slice(),
    ];
    for f in read_files {
        assert!(lookup.block_decision(f, 0).unwrap().is_some());
    }
    assert_eq!(lookup.loaded_files().len(), 3);
    assert_eq!(loader.calls.borrow().len(), 3, "must load ONLY the 3 queried file parts");
    eprintln!(
        "WP-175 cost guide: 2400 shards x 3000 blobs ({} refs) work={:?} fp={} cpu_ticks={cpu_ticks:?}, \
         peak RSS={:.2?} MiB; read_file called {}/3000 (mixed only); map job loaded 3/3000 file parts",
        out.total_blob_refs, out.work, out.fixed_point_steps, peak_mib, mixed_count,
    );
}

// ---------------------------------------------------------------------------
// FR1 mutant-killing & regression tests (M2-M7, M9-M12, SF1-SF6, B1, notes)

/// M2: a shard with NO section 40 (`facts: None`) MUST fail the fold and MUST
/// NEVER fold as "saw nothing" (`spec/migrate.md` §4.1).
#[test]
fn fold_rejects_shard_without_facts_section() {
    let mut store = BTreeMap::new();
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[d(1)]),
            ],
        ),
    );
    let shard_no_facts = make_shard_full(d(0x20), Phase::Map, None, None);
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x20), Some(shard_no_facts.clone())),
        ],
    };
    let err = fold(
        &shards,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap_err();
    assert!(matches!(err, FoldError::MissingObserver { observer, .. } if observer == d(0x20)));

    // Also verify `verify_basis` reports `ObserverMissing` when a basis observer lacks `facts`.
    let good = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b1]))),
        ],
    };
    let out = fold(
        &good,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let missing_facts = VecShards {
        items: vec![
            (
                d(0x10),
                Some(make_shard_consulted(d(0x10), true, vec![b1], out.root_digest, Vec::new())),
            ),
            (d(0x20), Some(shard_no_facts)),
        ],
    };
    let res = verify_basis(
        &out.basis,
        &out.parts_bytes,
        &missing_facts,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(res_stale(res), BasisStale::ObserverMissing { observer: d(0x20) });
}

/// M3 & M4: shard header mismatches, non-map phase, rule mismatch, duplicate observer,
/// missing blob, and conflicting block bounds across observers.
#[test]
#[allow(clippy::too_many_lines, reason = "exercises bad shard and blob guards in one test")]
fn fold_rejects_bad_shards_and_blobs() {
    let mut store = BTreeMap::new();
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 40,
                        close_offset: 41,
                        name: None,
                        members: Vec::new(),
                        barriers: Vec::new(),
                        has_skipped_group: false,
                        in_included_root: false,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let b_conflict = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 50,
                        close_offset: 51,
                        name: None,
                        members: Vec::new(),
                        barriers: Vec::new(),
                        has_skipped_group: false,
                        in_included_root: false,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );

    // Mismatched shard header observer.
    let s_wrong_obs =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x99), true, vec![b1])))] };
    assert!(matches!(
        fold(&s_wrong_obs, &store, &NoFiles, &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired)),
        Err(FoldError::BadShard { observer, .. }) if observer == d(0x10)
    ));

    // Non-map phase shard.
    let s_verify = VecShards {
        items: vec![(d(0x10), Some(make_shard_full(d(0x10), Phase::Verify, None, None)))],
    };
    assert!(matches!(
        fold(&s_verify, &store, &NoFiles, &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired)),
        Err(FoldError::BadShard { observer, .. }) if observer == d(0x10)
    ));

    // Rule mismatch.
    let other_rule = MigrateRule::parse("old_ns", "new_ns").unwrap();
    let s_rule = VecShards {
        items: vec![(
            d(0x10),
            Some(make_shard_full(
                d(0x10),
                Phase::Map,
                Some(Facts { rule: other_rule, pp_complete: true, blobs: vec![b1] }),
                None,
            )),
        )],
    };
    assert!(matches!(
        fold(&s_rule, &store, &NoFiles, &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired)),
        Err(FoldError::RuleMismatch { observer }) if observer == d(0x10)
    ));

    // Duplicate observer.
    let s_dup = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
        ],
    };
    assert!(matches!(
        fold(&s_dup, &store, &NoFiles, &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired)),
        Err(FoldError::BadShard { observer, .. }) if observer == d(0x10)
    ));

    // Missing blob in store.
    let s_missing_blob =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![d(0xAB)])))] };
    assert!(matches!(
        fold(&s_missing_blob, &store, &NoFiles, &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired)),
        Err(FoldError::BadBlob { blob, .. }) if blob == d(0xAB)
    ));

    // Conflicting block bounds across observers (SF-F1, FR6): no longer a bad blob. With no
    // stayer the opening folds as one block over the widest bounds and refuses nothing
    // (`fold_sff1_conflicting_bounds_split_at_root` covers the stayer case).
    let s_conflict = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b_conflict]))),
        ],
    };
    let out = fold(
        &s_conflict,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp = out.file_parts.get(b"/src/a.h".as_slice()).unwrap();
    assert_eq!(fp.blocks.len(), 1);
    assert!(fp.blocks[0].refusals.is_empty());
}

/// M5: policy `moves` overrides S2 (declared-only) and NEVER overrides S1 (dependency).
#[test]
fn fold_policy_moves_overrides_s2_never_s1() {
    let mut store = BTreeMap::new();
    let (k_s2, k_s1) = (d(1), d(2));
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k_s2,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::dead_decl()".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k_s1,
                            kind: KeyKind::Function,
                            dependency: true,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::dep_decl()".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_s2, k_s1],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                members_row(&[k_s2, k_s1]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1])))] };

    // Without policy: both stay (k_s2 via S2, k_s1 via S1+S2).
    let out_plain = fold(
        &shards,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(out_plain.stay_set.get(&k_s2), Some(&[StayReason::S2DeclaredOnly][..]));
    assert!(out_plain.stay_set.contains(&k_s1));

    // With `moves` on both: k_s2 moves (S2 overridden), k_s1 STILL stays (S1 never overridden)!
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse("moves legacy::dead_decl()\nmoves legacy::dep_decl()\n").unwrap();
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert!(!out.stay_set.contains(&k_s2), "moves must override S2");
    assert_eq!(
        out.stay_set.get(&k_s1),
        Some(&[StayReason::S1Dependency][..]),
        "moves must NEVER override S1"
    );
}

/// M6: S6 pins stay with `StayReason::S6Pin`, are sorted/deduped in `PinsPart`,
/// appear in `kept`, and propagate S7 to dependents.
#[test]
fn fold_s6_pins_stay_and_propagate_s7() {
    let mut store = BTreeMap::new();
    let (k_prim, k_spec) = (d(10), d(20));
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k_prim,
                            kind: KeyKind::ClassTemplate,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::T".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k_spec,
                            kind: KeyKind::Specialisation,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::T<int>".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k_prim, k_spec]),
                PrimariesFact { links: vec![PrimaryLink { dependent: k_spec, primary: k_prim }] }
                    .into_row(),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_prim, k_prim]; // duplicate pin must deduplicate canonically
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert_eq!(out.pins.pins, vec![k_prim]);
    assert_eq!(out.stay_set.get(&k_prim), Some(&[StayReason::S6Pin][..]));
    assert_eq!(out.stay_set.get(&k_spec), Some(&[StayReason::S7Primary][..]));
    assert!(out.stay_set.kept.binary_search(&k_prim).is_ok());
    assert!(out.stay_set.kept.binary_search(&k_spec).is_ok());
}

/// SF5 & M7 & cheap note:
/// - Extra observer in round -> `ObserverExtra`
/// - Missing section 41 -> `ConsultedMissing` (never skipped!)
/// - Wrong `consulted.basis` -> `ConsultedBasisMismatch`
/// - `verify_basis_with_prior` accepts unchanged prior shard & rejects prior shard
///   whose consulted key changed
/// - `verify_basis` opens each shard EXACTLY ONCE.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "end-to-end verify_basis coverage for SF5, M7 and single open"
)]
fn verify_basis_consulted_extra_prior_and_single_open() {
    struct OpenCountingShards {
        items: Vec<(Digest, Vec<u8>)>,
        opens: std::sync::atomic::AtomicUsize,
    }
    impl Shards for OpenCountingShards {
        fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
            self.opens.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(Some(self.items[index].1.clone()))
        }
        fn len(&self) -> usize {
            self.items.len()
        }
        fn observer(&self, index: usize) -> Digest {
            self.items[index].0
        }
    }

    let mut store = BTreeMap::new();
    let (k1, k2) = (d(1), d(2));
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k1,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::K1".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k2,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::K2".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k1, k2]),
            ],
        ),
    );
    let shards_b0 = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b1]))),
        ],
    };
    let b0 = fold(
        &shards_b0,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();

    // 1. Extra observer in round -> ObserverExtra.
    let shards_extra = VecShards {
        items: vec![
            (
                d(0x10),
                Some(make_shard_consulted(d(0x10), true, vec![b1], b0.root_digest, Vec::new())),
            ),
            (
                d(0x20),
                Some(make_shard_consulted(d(0x20), true, vec![b1], b0.root_digest, Vec::new())),
            ),
            (
                d(0x30),
                Some(make_shard_consulted(d(0x30), true, vec![b1], b0.root_digest, Vec::new())),
            ),
        ],
    };
    let res = verify_basis(
        &b0.basis,
        &b0.parts_bytes,
        &shards_extra,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(res_stale(res), BasisStale::ObserverExtra { observer: d(0x30) });

    // 2. Observer missing section 41 (`consulted: None`) -> ConsultedMissing (NOT skipped!).
    let shards_no_consult = VecShards {
        items: vec![
            (
                d(0x10),
                Some(make_shard_consulted(d(0x10), true, vec![b1], b0.root_digest, Vec::new())),
            ),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b1]))),
        ],
    };
    let res = verify_basis(
        &b0.basis,
        &b0.parts_bytes,
        &shards_no_consult,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(res_stale(res), BasisStale::ConsultedMissing { observer: d(0x20) });

    // 3. Stale `consulted.basis` -> ConsultedBasisMismatch.
    let wrong_basis = d(0xDD);
    let shards_stale_basis = VecShards {
        items: vec![
            (d(0x10), Some(make_shard_consulted(d(0x10), true, vec![b1], wrong_basis, Vec::new()))),
            (
                d(0x20),
                Some(make_shard_consulted(d(0x20), true, vec![b1], b0.root_digest, Vec::new())),
            ),
        ],
    };
    let res = verify_basis(
        &b0.basis,
        &b0.parts_bytes,
        &shards_stale_basis,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(
        res_stale(res),
        BasisStale::ConsultedBasisMismatch {
            observer: d(0x10),
            shard_basis: wrong_basis,
            expected_basis: b0.root_digest,
        }
    );

    // 4. Prior-basis check: B1 pins K1.
    //    - Observer 0x10 planned under B0 consulting ONLY K2 (unchanged!) -> valid reuse!
    //    - Observer 0x20 planned under B0 consulting K1 (CHANGED!) -> MUST be rejected!
    let mut opts_b1 = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts_b1.pins = vec![k1];
    let b1_out = fold(&shards_b0, &store, &NoFiles, &mut opts_b1).unwrap();

    let mut l_k2 = BasisLookup::new(&b0.basis, &b0.parts_bytes);
    assert!(!l_k2.is_stay(&k2).unwrap());
    let c_k2 = l_k2.into_consulted();

    let mut l_k1 = BasisLookup::new(&b0.basis, &b0.parts_bytes);
    assert!(!l_k1.is_stay(&k1).unwrap());
    let c_k1 = l_k1.into_consulted();

    let mut prior: BTreeMap<Digest, (&slip_model::BasisRoot, &dyn BasisPartLoader)> =
        BTreeMap::new();
    prior.insert(b0.root_digest, (&b0.basis, &b0.parts_bytes));

    // 0x10 reused (only K2), 0x20 stale under B0 (consulted K1 which changed!) -> REJECTED!
    let shards_should_remap = VecShards {
        items: vec![
            (
                d(0x10),
                Some(make_shard_consulted(d(0x10), true, vec![b1], c_k2.basis, c_k2.keys.clone())),
            ),
            (d(0x20), Some(make_shard_consulted(d(0x20), true, vec![b1], c_k1.basis, c_k1.keys))),
        ],
    };
    let mut opts_check = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts_check.pins = vec![k1];
    let res = verify_basis_with_prior(
        &b1_out.basis,
        &b1_out.parts_bytes,
        &prior,
        &shards_should_remap,
        &store,
        &NoFiles,
        &mut opts_check,
    )
    .unwrap();
    assert_eq!(
        res_stale(res),
        BasisStale::ConsultedBasisMismatch {
            observer: d(0x20),
            shard_basis: b0.root_digest,
            expected_basis: b1_out.root_digest,
        }
    );

    // 0x10 reused (only K2, unchanged), 0x20 remapped under B1 -> FRESH, and each shard opened ONCE!
    let counting = OpenCountingShards {
        items: vec![
            (d(0x10), make_shard_consulted(d(0x10), true, vec![b1], c_k2.basis, c_k2.keys)),
            (
                d(0x20),
                make_shard_consulted(d(0x20), true, vec![b1], b1_out.root_digest, Vec::new()),
            ),
        ],
        opens: std::sync::atomic::AtomicUsize::new(0),
    };
    let mut opts_ok = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts_ok.pins = vec![k1];
    let res = verify_basis_with_prior(
        &b1_out.basis,
        &b1_out.parts_bytes,
        &prior,
        &counting,
        &store,
        &NoFiles,
        &mut opts_ok,
    )
    .unwrap();
    assert!(matches!(res, BasisCheckOutcome::Fresh(_)));
    assert_eq!(
        counting.opens.load(std::sync::atomic::Ordering::Relaxed),
        2,
        "verify_basis must open each shard ONCE (not twice)"
    );
}

/// M9 & SF4: `observers_to_remap` remaps observers on wrong `basis` and on changes to
/// residents, local residents, pins, block decisions, file extensions and root extensions.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "tests remapping across all seven consulted basis domains"
)]
fn observers_to_remap_remaps_wrong_basis_and_all_part_kinds() {
    struct ExtRule(Vec<u8>);
    impl FoldRule for ExtRule {
        fn name(&self) -> &'static str {
            "ext"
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
            Ok(vec![FactRow { kind: 9, payload: self.0.clone() }])
        }
        fn finish_root(&mut self, _: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
            Ok(vec![FactRow { kind: 11, payload: self.0.clone() }])
        }
    }

    let mut store = BTreeMap::new();
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 40,
                        close_offset: 41,
                        name: None,
                        members: vec![MemberUnit { lo: 20, hi: 35, key: d(1) }],
                        barriers: Vec::new(),
                        has_skipped_group: false,
                        in_included_root: false,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let b2 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: d(1),
                        kind: KeyKind::Class,
                        dependency: true,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![
                        NamespaceOpening {
                            macro_placements: Vec::new(),
                            namespace_path: vec![b"legacy".to_vec()],
                            is_inline: false,
                            owned_macro: false,
                            open_offset: 0,
                            body_lo: 18,
                            body_hi: 40,
                            close_offset: 41,
                            name: None,
                            members: vec![MemberUnit { lo: 20, hi: 35, key: d(1) }],
                            barriers: Vec::new(),
                            has_skipped_group: false,
                            in_included_root: false,
                            unkeyed: Vec::new(),
                            unnamed: Vec::new(),
                        },
                        NamespaceOpening {
                            macro_placements: Vec::new(),
                            namespace_path: vec![b"legacy".to_vec()],
                            is_inline: false,
                            owned_macro: false,
                            open_offset: 50,
                            body_lo: 68,
                            body_hi: 90,
                            close_offset: 91,
                            name: None,
                            members: vec![MemberUnit { lo: 70, hi: 85, key: d(77) }],
                            barriers: Vec::new(),
                            has_skipped_group: false,
                            in_included_root: false,
                            unkeyed: Vec::new(),
                            unnamed: Vec::new(),
                        },
                    ],
                }
                .into_row(),
                ExistingFact {
                    program_wide: vec![ExistingEntry {
                        key: d(50),
                        kind: KeyKind::Class,
                        name: "acme::R".to_owned(),
                    }],
                    local: vec![ExistingEntry {
                        key: d(51),
                        kind: KeyKind::Variable,
                        name: "acme::loc".to_owned(),
                    }],
                }
                .into_row(),
            ],
        ),
    );

    let s1 = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1])))] };
    let mut o1 = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    o1.rules.push(Box::new(ExtRule(b"v1".to_vec())));
    let old = fold(&s1, &store, &NoFiles, &mut o1).unwrap();

    let s2 = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b2])))] };
    let mut o2 = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    o2.pins = vec![d(77)];
    o2.rules.push(Box::new(ExtRule(b"v2".to_vec())));
    let new = fold(&s2, &store, &NoFiles, &mut o2).unwrap();

    // Build 7 observers, each querying one specific domain, plus 1 observer querying nothing changed
    // and 1 observer with a stale basis digest.
    let mut l_res = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert!(!l_res.is_resident(&d(50)).unwrap());
    let mut l_loc = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert!(!l_loc.is_local_resident(&d(51), b"/src/a.h").unwrap());
    let mut l_pin = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert!(!l_pin.is_pinned(&d(77)).unwrap());
    let mut l_blk = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert!(l_blk.block_decision(b"/src/a.h", 0).unwrap().is_some());
    let mut l_file_ext = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert_eq!(
        l_file_ext.file_extension(b"/src/a.h", 9).unwrap().as_deref(),
        Some(b"v1".as_slice())
    );
    let mut l_root_ext = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert_eq!(l_root_ext.root_extension(11), Some(b"v1".as_slice()));
    let mut l_clean = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert!(!l_clean.is_stay(&d(99)).unwrap());
    let c_wrong_basis = Consulted { basis: d(0xEE), keys: Vec::new() };

    let to_remap = observers_to_remap(
        &old.basis,
        &old.parts_bytes,
        &new.basis,
        &new.parts_bytes,
        &[
            (d(1), l_res.into_consulted()),
            (d(2), l_loc.into_consulted()),
            (d(3), l_pin.into_consulted()),
            (d(4), l_blk.into_consulted()),
            (d(5), l_file_ext.into_consulted()),
            (d(6), l_root_ext.into_consulted()),
            (d(7), l_clean.into_consulted()),
            (d(8), c_wrong_basis),
        ],
    )
    .unwrap();
    assert_eq!(to_remap, vec![d(1), d(2), d(3), d(4), d(5), d(6), d(8)]);
}

/// WP-300 (design 194r §2.3; was SF3 & M10): the fold reads no file bytes. A `Mixed`
/// block folds with no file at all, its runs are decided from member rows only (no
/// gap scan: a stray `;` or an unclosed `/*` between two rows changes nothing), and a
/// point `Directive` row between two stayers lies inside their run.
#[test]
#[allow(clippy::too_many_lines, reason = "two fixtures, five byte variants")]
fn fold_mixed_needs_no_file_and_runs_from_rows() {
    let mut store = BTreeMap::new();
    let (ks1, ks2, km) = (d(1), d(2), d(3));
    let b_mixed = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/m.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: ks1,
                            kind: KeyKind::Class,
                            dependency: true,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::S1".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: ks2,
                            kind: KeyKind::Class,
                            dependency: true,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::S2".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: km,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::M".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 80,
                        close_offset: 81,
                        name: None,
                        members: vec![
                            MemberUnit { lo: 20, hi: 30, key: ks1 },
                            MemberUnit { lo: 45, hi: 55, key: ks2 },
                            MemberUnit { lo: 60, hi: 75, key: km },
                        ],
                        barriers: Vec::new(),
                        has_skipped_group: false,
                        in_included_root: false,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b_mixed])))] };

    let fold_with =
        |shards: &VecShards, store: &BTreeMap<Digest, Vec<u8>>, files: &dyn FileSource| {
            fold(
                shards,
                store,
                files,
                &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
            )
            .unwrap()
        };

    // No file bytes at all: the `Mixed` block folds, one run over both stayers.
    let out = fold_with(&shards, &store, &NoFiles);
    assert_eq!(out.file_parts[b"/src/m.h".as_slice()].blocks[0].runs.len(), 1);
    let digest = out.root_digest;

    // Whatever the bytes between the rows, the same runs and the same basis; and
    // `read_file` is never called.
    let mut blank = vec![b' '; 90];
    blank[32..40].copy_from_slice(b"/* ok */");
    let mut token = vec![b' '; 90];
    token[35] = b';';
    let mut open_comment = vec![b' '; 90];
    open_comment[32..36].copy_from_slice(b"/* x");
    for bytes in [blank, token, open_comment] {
        let mut files = BTreeMap::new();
        files.insert(b"/src/m.h".to_vec(), bytes);
        let out = fold_with(&shards, &store, &files);
        assert_eq!(out.file_parts[b"/src/m.h".as_slice()].blocks[0].runs.len(), 1);
        assert_eq!(out.root_digest, digest);
    }
    let counter = CountingSyntheticFiles { reads: std::sync::atomic::AtomicUsize::new(0) };
    let out = fold_with(&shards, &store, &counter);
    assert_eq!(out.root_digest, digest);
    assert_eq!(counter.reads.load(std::sync::atomic::Ordering::Relaxed), 0);

    // A point `Directive` row between the stayers (a `#define`) stays inside the run.
    let b_point = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/m.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: ks1,
                            kind: KeyKind::Class,
                            dependency: true,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::S1".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: ks2,
                            kind: KeyKind::Class,
                            dependency: true,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::S2".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: km,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::M".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 80,
                        close_offset: 81,
                        name: None,
                        members: vec![
                            MemberUnit { lo: 20, hi: 30, key: ks1 },
                            MemberUnit { lo: 45, hi: 55, key: ks2 },
                            MemberUnit { lo: 60, hi: 75, key: km },
                        ],
                        barriers: vec![MemberBarrier {
                            lo: 42,
                            hi: 42,
                            kind: BarrierKind::Directive,
                        }],
                        has_skipped_group: false,
                        in_included_root: false,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let shards_pt =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b_point])))] };
    let out_pt = fold_with(&shards_pt, &store, &NoFiles);
    assert_eq!(out_pt.file_parts[b"/src/m.h".as_slice()].blocks[0].runs.len(), 1);
}

/// SF1 & M11: an entity that is a dependency entity in every observer is excluded
/// from `kept`, even when it ALSO has S2, S3 or S7 reasons (`[S1, S2]`, `[S1, S3]`).
#[test]
fn fold_kept_excludes_all_observer_dependency_regardless_of_reasons() {
    let mut store = BTreeMap::new();
    let (k_dep_s2, k_dep_two_obs) = (d(1), d(2));
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k_dep_s2,
                            kind: KeyKind::Function,
                            dependency: true,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::dep_s2()".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k_dep_two_obs,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::TwoObs".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_dep_s2],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                members_row(&[k_dep_s2, k_dep_two_obs]),
            ],
        ),
    );
    let b2 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/dep/b.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: k_dep_two_obs,
                        kind: KeyKind::Class,
                        dependency: true,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::TwoObs".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
            ],
        ),
    );
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b1, b2]))),
        ],
    };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse("stay legacy::dep_s2()\n").unwrap();
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();

    // k_dep_s2 has [S1Dependency, S2DeclaredOnly, S3Policy] AND is dependency in every observer ->
    // MUST NOT be in `kept`!
    assert_eq!(
        out.stay_set.get(&k_dep_s2),
        Some(&[StayReason::S1Dependency, StayReason::S2DeclaredOnly, StayReason::S3Policy][..])
    );
    assert!(out.stay_set.kept.binary_search(&k_dep_s2).is_err());

    // k_dep_two_obs was seen as owned in one observer and dependency in another -> IS in `kept`!
    assert!(out.stay_set.kept.binary_search(&k_dep_two_obs).is_ok());
}

fn member(member: Digest, unit: Digest, is_virtual: bool, name: &str) -> DeclaredOnlyMember {
    DeclaredOnlyMember { member, unit, is_virtual, name: name.to_owned() }
}

/// SF2: synthetic fold test covering class members — unused non-virtual does NOT pin,
/// virtual pins, used non-virtual pins, defined cancels S2, incomplete use record pins.
#[test]
fn fold_s2_class_members_virtual_used_unused_and_incomplete() {
    let mut store = BTreeMap::new();
    let (cls_unused, m_unused) = (d(1), d(11));
    let (cls_virt, m_virt) = (d(2), d(12));
    let (cls_used, m_used) = (d(3), d(13));
    let (cls_def, m_def) = (d(4), d(14));

    let b_decl = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/c.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: Vec::new(),
                    declared_only_members: vec![
                        member(m_unused, cls_unused, false, "legacy::C1::unused"),
                        member(m_virt, cls_virt, true, "legacy::C2::virt"),
                        member(m_used, cls_used, false, "legacy::C3::used"),
                        member(m_def, cls_def, true, "legacy::C4::def"),
                    ],
                }
                .into_row(),
                members_row(&[cls_unused, cls_virt, cls_used, cls_def]),
            ],
        ),
    );
    let b_use_and_def = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/u.cpp".to_vec(),
            vec![
                DefinedFact {
                    defined: vec![m_def],
                    declared_only: Vec::new(),
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                UsedDeclaredOnlyFact { used: vec![m_used], incomplete: false }.into_row(),
            ],
        ),
    );
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b_decl]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b_decl, b_use_and_def]))),
        ],
    };
    let out = fold(
        &shards,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    // Member keys themselves are NEVER units in stay_set!
    for mk in [m_unused, m_virt, m_used, m_def] {
        assert!(!out.stay_set.contains(&mk), "class member must not enter stay_set");
    }
    assert!(!out.stay_set.contains(&cls_unused), "unused non-virtual member must not pin class");
    assert_eq!(out.stay_set.get(&cls_virt), Some(&[StayReason::S2DeclaredOnly][..]));
    assert_eq!(out.stay_set.get(&cls_used), Some(&[StayReason::S2DeclaredOnly][..]));
    assert!(!out.stay_set.contains(&cls_def), "member defined in another observer must not pin");
    // WP-406: the stay explanation names the members that hold a class (its `via`).
    let via_of = |out: &FoldOutput, cls: Digest| -> Vec<(Digest, String)> {
        out.stay_why.iter().find(|w| w.key == cls).map(|w| w.via.clone()).unwrap_or_default()
    };
    assert_eq!(via_of(&out, cls_virt), vec![(m_virt, "legacy::C2::virt".to_owned())]);
    assert_eq!(via_of(&out, cls_used), vec![(m_used, "legacy::C3::used".to_owned())]);

    // Incomplete use record counts as using every declared-only member (pins cls_unused too!).
    let b_inc = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/inc.cpp".to_vec(),
            vec![UsedDeclaredOnlyFact { used: Vec::new(), incomplete: true }.into_row()],
        ),
    );
    let shards_inc = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b_decl]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b_decl, b_use_and_def, b_inc]))),
        ],
    };
    let out_inc = fold(
        &shards_inc,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(out_inc.stay_set.get(&cls_unused), Some(&[StayReason::S2DeclaredOnly][..]));
    assert!(!out_inc.stay_set.contains(&cls_def), "defined member still does not pin");
}

/// S2, S3, S5 & SF6: `stay legacy::compat::*`, normalised signature matching (`const legacy::Mine&`
/// matches `const legacy::Mine &`), `stay legacy::empty::*` naming nothing, verbatim
/// `PolicyNamesNothing` message (`09` §3.1), and rejection of withdrawn `stay-namespace` /
/// `allow-overload`.
#[test]
fn fold_policy_wildcard_normalised_sig_and_s2_s5_guards() {
    let mut store = BTreeMap::new();
    let (k_fn, k_compat, k_other) = (d(1), d(2), d(3));
    let b1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k_fn,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::hash_value(const legacy::Mine &)".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k_compat,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::compat::Old".to_owned(),
                            namespace_path: vec![b"legacy".to_vec(), b"compat".to_vec()],
                        },
                        OwnershipEntry {
                            key: k_other,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::Fresh".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k_fn, k_compat, k_other]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse(
        "stay legacy::hash_value(const legacy::Mine&)\n\
         stay legacy::compat::*\n",
    )
    .unwrap();
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert_eq!(out.stay_set.get(&k_fn), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.stay_set.get(&k_compat), Some(&[StayReason::S3Policy][..]));
    assert!(!out.stay_set.contains(&k_other));

    // S2 & MF-C: withdrawn `stay-namespace` and `allow-overload` print the trimmed line text.
    let err_sn = Policy::parse("stay-namespace legacy::compat\n").unwrap_err();
    assert_eq!(err_sn.to_string(), "policy: stay-namespace legacy::compat: unknown entry");
    let err_ao = Policy::parse("\nallow-overload acme::over()\n").unwrap_err();
    assert_eq!(err_ao.to_string(), "policy: allow-overload acme::over(): unknown entry");

    // S5: `PolicyNamesNothing` message matches `09` §3.1 and `stay-s3-policy-names-nothing`
    // verbatim: `policy: <entry line> names no entity`.
    let mut opts_bad = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts_bad.policy = Policy::parse("stay legacy::does_not_exist()\n").unwrap();
    let err = fold(&shards, &store, &NoFiles, &mut opts_bad).unwrap_err();
    assert!(matches!(err, FoldError::PolicyNamesNothing { .. }));
    assert_eq!(err.to_string(), "policy: stay legacy::does_not_exist() names no entity");

    // Wildcard `stay <ns>::*` naming no entity also fails with `PolicyNamesNothing`.
    let mut opts_wild_bad = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts_wild_bad.policy = Policy::parse("stay legacy::empty_ns::*\n").unwrap();
    let err_wild = fold(&shards, &store, &NoFiles, &mut opts_wild_bad).unwrap_err();
    assert!(matches!(err_wild, FoldError::PolicyNamesNothing { .. }));
    assert_eq!(err_wild.to_string(), "policy: stay legacy::empty_ns::* names no entity");
}

/// SF2': `incomplete` applies per observer ONLY to the declared-only members that
/// observer saw — never pooled across observers (`09` §4 S2).
#[test]
fn fold_sf2_incomplete_is_per_observer_never_pooled() {
    let mut store = BTreeMap::new();
    let (cls_a, mem_a) = (d(1), d(11));
    let (cls_b, mem_b) = (d(2), d(12));

    let blob_a = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/nc.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: Vec::new(),
                    declared_only_members: vec![member(mem_a, cls_a, false, "")],
                }
                .into_row(),
                members_row(&[cls_a]),
            ],
        ),
    );
    let blob_b_def = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/ov.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: Vec::new(),
                    declared_only_members: vec![member(mem_b, cls_b, false, "")],
                }
                .into_row(),
                members_row(&[cls_b]),
            ],
        ),
    );
    let blob_b_inc = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/b.cpp".to_vec(),
            vec![UsedDeclaredOnlyFact { used: Vec::new(), incomplete: true }.into_row()],
        ),
    );

    // Observer 1 sees `nc.h` cleanly; Observer 2 sees `ov.h` + incomplete use record in `b.cpp`.
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![blob_a]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![blob_b_def, blob_b_inc]))),
        ],
    };
    let out = fold(
        &shards,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(
        !out.stay_set.contains(&cls_a),
        "observer 2's incomplete use record must NOT pin cls_a seen only by observer 1"
    );
    assert_eq!(
        out.stay_set.get(&cls_b),
        Some(&[StayReason::S2DeclaredOnly][..]),
        "observer 2's incomplete use record MUST pin cls_b seen by observer 2"
    );
}

/// Shards with the file that each observer is of.
struct NamedShards {
    items: Vec<(Digest, String, Vec<u8>)>,
}

impl Shards for NamedShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.items[index].2.clone()))
    }
    fn len(&self) -> usize {
        self.items.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.items[index].0
    }
    fn observer_file(&self, index: usize) -> Option<String> {
        Some(self.items[index].1.clone())
    }
}

/// SF2' (`09` §3.1): an observer with an error diagnostic fails the fold with
/// `FoldError::ObserverErrors` naming each such observer and its first error.
#[test]
fn fold_rejects_observer_with_error_diagnostic() {
    let make_err_shard = |obs: Digest, msg: &str| {
        let mut s = Shard {
            observer: obs,
            phase: Phase::Map,
            round: 0,
            outcome: Outcome {
                status: Status::Diagnosed,
                errors: 1,
                warnings: 0,
                message: msg.to_owned(),
            },
            inputs: None,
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
            facts: Some(Facts { rule: rule(), pp_complete: false, blobs: Vec::new() }),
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
        };
        s.facts.as_mut().unwrap().blobs.sort();
        s.to_bytes()
    };

    let shards = NamedShards {
        items: vec![
            (d(0x10), "/src/ok.cpp".to_owned(), make_shard(d(0x10), true, Vec::new())),
            (
                d(0x20),
                "/src/bad.cpp".to_owned(),
                make_err_shard(d(0x20), "/src/bad.cpp:4:14: use of undeclared identifier 'nope'"),
            ),
        ],
    };
    let err = fold(
        &shards,
        &BTreeMap::new(),
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap_err();
    assert_eq!(
        err,
        FoldError::ObserverErrors {
            observers: vec![ObserverError {
                observer: d(0x20),
                file: "/src/bad.cpp".to_owned(),
                errors: 1,
                first_error: "/src/bad.cpp:4:14: use of undeclared identifier 'nope'".to_owned(),
            }],
        }
    );
    assert_eq!(
        err.to_string(),
        "observer /src/bad.cpp has errors: /src/bad.cpp:4:14: use of undeclared identifier 'nope'"
    );
}

/// Kills O2 (nested movers uncounted), O3 (nested skipped group uncounted), and
/// O7 (adjacent `}}` containment boundary `aj.close_offset == ai.body_hi`).
#[test]
#[allow(clippy::too_many_lines, reason = "covers O2, O3 and O7 nested-opening cases together")]
fn fold_nested_block_kills_o2_o3_o7() {
    let (k_stay, k_move) = (d(1), d(2));

    // O2: outer block has ONLY a direct stayer; nested block has a mover.
    let src_o2 = b"namespace legacy {\nvoid s();\nnamespace a { struct M {}; }\n}\n";
    let mut store = BTreeMap::new();
    let mut files = BTreeMap::new();
    files.insert(b"/src/o2.h".to_vec(), src_o2.to_vec());
    let b_o2 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/o2.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_stay],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![
                        NamespaceOpening {
                            macro_placements: Vec::new(),
                            namespace_path: vec![b"legacy".to_vec()],
                            is_inline: false,
                            owned_macro: false,
                            open_offset: 0,
                            body_lo: 18,
                            body_hi: 58,
                            close_offset: 59,
                            name: None,
                            members: vec![MemberUnit { lo: 19, hi: 28, key: k_stay }],
                            barriers: Vec::new(),
                            has_skipped_group: false,
                            in_included_root: false,
                            unkeyed: Vec::new(),
                            unnamed: Vec::new(),
                        },
                        NamespaceOpening {
                            macro_placements: Vec::new(),
                            namespace_path: vec![b"legacy".to_vec(), b"a".to_vec()],
                            is_inline: false,
                            owned_macro: false,
                            open_offset: 29,
                            body_lo: 42,
                            body_hi: 56,
                            close_offset: 57,
                            name: None,
                            members: vec![MemberUnit { lo: 43, hi: 55, key: k_move }],
                            barriers: Vec::new(),
                            has_skipped_group: false,
                            in_included_root: false,
                            unkeyed: Vec::new(),
                            unnamed: Vec::new(),
                        },
                    ],
                }
                .into_row(),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b_o2])))] };
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp = out.file_parts.get(b"/src/o2.h".as_slice()).unwrap();
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::Mixed, "O2: outer must be Mixed");
    assert_eq!(fp.blocks[0].runs.len(), 1);
    assert_eq!(fp.blocks[1].disposition, BlockDisposition::AllMovers);

    // O3: outer block has ONLY a direct stayer; nested block has a skipped group.
    let src_o3 = b"namespace legacy {\nvoid s();\nnamespace a {\n#if 0\nint x;\n#endif\n}\n}\n";
    let mut store3 = BTreeMap::new();
    let mut files3 = BTreeMap::new();
    files3.insert(b"/src/o3.h".to_vec(), src_o3.to_vec());
    let b_o3 = put_blob(
        &mut store3,
        &FactBlob::new(
            b"/src/o3.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_stay],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![
                        NamespaceOpening {
                            macro_placements: Vec::new(),
                            namespace_path: vec![b"legacy".to_vec()],
                            is_inline: false,
                            owned_macro: false,
                            open_offset: 0,
                            body_lo: 18,
                            body_hi: 65,
                            close_offset: 66,
                            name: None,
                            members: vec![MemberUnit { lo: 19, hi: 28, key: k_stay }],
                            barriers: Vec::new(),
                            has_skipped_group: false,
                            in_included_root: false,
                            unkeyed: Vec::new(),
                            unnamed: Vec::new(),
                        },
                        NamespaceOpening {
                            macro_placements: Vec::new(),
                            namespace_path: vec![b"legacy".to_vec(), b"a".to_vec()],
                            is_inline: false,
                            owned_macro: false,
                            open_offset: 29,
                            body_lo: 42,
                            body_hi: 63,
                            close_offset: 64,
                            name: None,
                            members: Vec::new(),
                            barriers: Vec::new(),
                            has_skipped_group: true,
                            in_included_root: false,
                            unkeyed: Vec::new(),
                            unnamed: Vec::new(),
                        },
                    ],
                }
                .into_row(),
            ],
        ),
    );
    let shards3 = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b_o3])))] };
    let out3 = fold(
        &shards3,
        &store3,
        &files3,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp3 = out3.file_parts.get(b"/src/o3.h".as_slice()).unwrap();
    // D-skip (WP-252, design 195-Ka §2.3): a skipped group no reading read decides no
    // disposition. Until WP-252 the outer opening was `Mixed` (renamed, its stayer
    // wrapped); now nothing is parsed but the stayer, so the root is kept.
    assert_eq!(fp3.blocks[0].disposition, BlockDisposition::AllStayers, "O3: D-skip keeps it");
    assert_eq!(fp3.blocks[1].disposition, BlockDisposition::AllMovers, "O3: empty inner");
    assert!(fp3.blocks.iter().all(|b| b.runs.is_empty() && b.refusals.is_empty()));

    // O7: inner closing brace directly precedes outer closing brace (`}}`: aj.close_offset == ai.body_hi).
    let src_o7 = b"namespace legacy { struct M {}; namespace a { void s(); }}";
    let mut store7 = BTreeMap::new();
    let mut files7 = BTreeMap::new();
    files7.insert(b"/src/o7.h".to_vec(), src_o7.to_vec());
    let b_o7 = put_blob(
        &mut store7,
        &FactBlob::new(
            b"/src/o7.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_stay],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![
                        NamespaceOpening {
                            macro_placements: Vec::new(),
                            namespace_path: vec![b"legacy".to_vec()],
                            is_inline: false,
                            owned_macro: false,
                            open_offset: 0,
                            body_lo: 18,
                            body_hi: 57,
                            close_offset: 58,
                            name: None,
                            members: vec![MemberUnit { lo: 19, hi: 31, key: k_move }],
                            barriers: Vec::new(),
                            has_skipped_group: false,
                            in_included_root: false,
                            unkeyed: Vec::new(),
                            unnamed: Vec::new(),
                        },
                        NamespaceOpening {
                            macro_placements: Vec::new(),
                            namespace_path: vec![b"legacy".to_vec(), b"a".to_vec()],
                            is_inline: false,
                            owned_macro: false,
                            open_offset: 32,
                            body_lo: 45,
                            body_hi: 56,
                            close_offset: 57, // == outer body_hi!
                            name: None,
                            members: vec![MemberUnit { lo: 46, hi: 55, key: k_stay }],
                            barriers: Vec::new(),
                            has_skipped_group: false,
                            in_included_root: false,
                            unkeyed: Vec::new(),
                            unnamed: Vec::new(),
                        },
                    ],
                }
                .into_row(),
            ],
        ),
    );
    let shards7 = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b_o7])))] };
    let out7 = fold(
        &shards7,
        &store7,
        &files7,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp7 = out7.file_parts.get(b"/src/o7.h".as_slice()).unwrap();
    assert_eq!(
        fp7.blocks[0].disposition,
        BlockDisposition::Mixed,
        "O7: outer must see inner at }}"
    );
    assert_eq!(fp7.blocks[1].disposition, BlockDisposition::Mixed);
    // The stayer is all that the inner opening holds: its run is the opening's (WP-932).
    let ends: Vec<_> = fp7.blocks[0].runs.iter().map(|run| run.hi).collect();
    assert_eq!((ends, fp7.blocks[1].runs.len()), (vec![57], 0));
}

/// W1 / W2 / N2 / N3: block refusals for mixed `#include` (`include_split`),
/// mixed macro expansion (`macro_body`), included-root `Mixed` block (`include_split`),
/// and macro-written braces with `body_lo == open_offset` (`macro_body`).
#[test]
#[allow(clippy::too_many_lines, reason = "covers W1, W2, N2 and N3 block refusal cases together")]
fn fold_block_refusals_w1_w2_n2_n3() {
    let (k_stay, k_move) = (d(1), d(2));

    // W1 mixed include & W2 mixed macro invocation.
    let src = b"namespace legacy {\n#include \"mix.inc\"\nDECL_BOTH(s, m)\n}\n";
    let mut store = BTreeMap::new();
    let mut files = BTreeMap::new();
    files.insert(b"/src/w.h".to_vec(), src.to_vec());
    let b = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/w.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_stay],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 54,
                        close_offset: 55,
                        name: None,
                        members: vec![
                            MemberUnit { lo: 19, hi: 37, key: k_stay },
                            MemberUnit { lo: 19, hi: 37, key: k_move },
                            MemberUnit { lo: 38, hi: 53, key: k_stay },
                            MemberUnit { lo: 38, hi: 53, key: k_move },
                        ],
                        barriers: vec![
                            MemberBarrier { lo: 19, hi: 37, kind: BarrierKind::Include },
                            MemberBarrier { lo: 38, hi: 53, kind: BarrierKind::MacroExpansion },
                        ],
                        has_skipped_group: false,
                        in_included_root: false,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp = out.file_parts.get(b"/src/w.h".as_slice()).unwrap();
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp.blocks[0].runs.is_empty(), "refused spans must not emit wrap runs");
    // WP-252 (rule H-F): the stayers of the refused spans are in no run, so the root
    // also refuses `stay_not_honoured` at its extent, pinning its subtree movers.
    assert_eq!(fp.blocks[0].refusals.len(), 3);
    assert_eq!(fp.blocks[0].refusals[0].kind, BlockRefusalKind::StayNotHonoured);
    assert_eq!(
        (fp.blocks[0].refusals[0].lo, fp.blocks[0].refusals[0].hi),
        (fp.blocks[0].open_offset, fp.blocks[0].close_offset)
    );
    assert_eq!(fp.blocks[0].refusals[0].pins, vec![k_move]);
    assert_eq!(fp.blocks[0].refusals[1].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(fp.blocks[0].refusals[1].pins, vec![k_move]);
    assert_eq!(fp.blocks[0].refusals[2].kind, BlockRefusalKind::MacroBody);
    assert_eq!(fp.blocks[0].refusals[2].pins, vec![k_move]);

    // N2: owned included file with `in_included_root == true` and Mixed disposition -> `include_split`.
    let src_n2 = b"namespace a { void s(); struct M {}; }\n";
    let mut store2 = BTreeMap::new();
    let mut files2 = BTreeMap::new();
    files2.insert(b"/src/n2.h".to_vec(), src_n2.to_vec());
    let b2 = put_blob(
        &mut store2,
        &FactBlob::new(
            b"/src/n2.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_stay],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec(), b"a".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 13,
                        body_hi: 37,
                        close_offset: 38,
                        name: None,
                        members: vec![
                            MemberUnit { lo: 14, hi: 23, key: k_stay },
                            MemberUnit { lo: 24, hi: 36, key: k_move },
                        ],
                        barriers: Vec::new(),
                        has_skipped_group: false,
                        in_included_root: true,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let shards2 = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b2])))] };
    let out2 = fold(
        &shards2,
        &store2,
        &files2,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp2 = out2.file_parts.get(b"/src/n2.h".as_slice()).unwrap();
    assert_eq!(fp2.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp2.blocks[0].runs.is_empty());
    // WP-252: rule H-F beside it (the stayer is in no run of the refused root).
    assert_eq!(fp2.blocks[0].refusals.len(), 2);
    assert_eq!(fp2.blocks[0].refusals[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(fp2.blocks[0].refusals[0].pins, vec![k_move]);
    assert_eq!(fp2.blocks[0].refusals[1].kind, BlockRefusalKind::StayNotHonoured);
    assert_eq!(fp2.blocks[0].refusals[1].pins, vec![k_move]);

    // N3: macro-written braces (`body_lo == open_offset`) -> `macro_body`.
    let src_n3 = b"OPEN_NS\nstruct M {};\nCLOSE_NS\n";
    let mut store3 = BTreeMap::new();
    let mut files3 = BTreeMap::new();
    files3.insert(b"/src/n3.h".to_vec(), src_n3.to_vec());
    let b3 = put_blob(
        &mut store3,
        &FactBlob::new(
            b"/src/n3.h".to_vec(),
            vec![
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 0, // == open_offset!
                        body_hi: 29,
                        close_offset: 29,
                        name: None,
                        members: vec![MemberUnit { lo: 8, hi: 20, key: k_move }],
                        barriers: Vec::new(),
                        has_skipped_group: false,
                        in_included_root: false,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let shards3 = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b3])))] };
    let out3 = fold(
        &shards3,
        &store3,
        &files3,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp3 = out3.file_parts.get(b"/src/n3.h".as_slice()).unwrap();
    assert_eq!(fp3.blocks[0].disposition, BlockDisposition::AllMovers);
    assert_eq!(fp3.blocks[0].refusals.len(), 1);
    assert_eq!(fp3.blocks[0].refusals[0].kind, BlockRefusalKind::MacroBody);
    assert_eq!(fp3.blocks[0].refusals[0].pins, vec![k_move]);
}

/// Cheap note: fixed-point iteration cap fails closed on a non-converging rule.
#[test]
fn fold_fixed_point_cap_fails_closed() {
    struct RunawayRule(u64);
    impl FoldRule for RunawayRule {
        fn name(&self) -> &'static str {
            "runaway"
        }
        fn fact_kinds(&self) -> &[u64] {
            &[]
        }
        fn ingest(&mut self, _: &[u8], _: u64, _: &[u8], _: u64) -> Result<(), String> {
            Ok(())
        }
        fn step_stay(&mut self, _: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
            self.0 += 1;
            Ok(vec![(d_u64(self.0), StayReason::S4Adl)])
        }
    }

    let store = BTreeMap::new();
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, Vec::new())))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.max_fixed_point_steps = 8;
    opts.rules.push(Box::new(RunawayRule(0)));
    let err = fold(&shards, &store, &NoFiles, &mut opts).unwrap_err();
    assert_eq!(err, FoldError::FixedPointLimit { limit: 8 });
}

/// WA2: two observers seeing the same opening under different `(namespace_path, in_included_root)`
/// views must refuse `include_split` pinning subtree movers across all views when the block is
/// `AllMovers` or `Mixed`, and allow it cleanly when `AllStayers`.
#[test]
fn fold_wa2_disagreeing_views_refuse_include_split_unless_all_stayers() {
    let (k_m1, k_m2) = (d(1), d(2));
    let mut store = BTreeMap::new();
    // Observer 1 sees `x.h` at file scope: path=["legacy"], in_included_root=false.
    let b_obs1 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/x.h".to_vec(),
            vec![
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 35,
                        close_offset: 36,
                        name: None,
                        members: vec![MemberUnit { lo: 19, hi: 34, key: k_m1 }],
                        barriers: Vec::new(),
                        has_skipped_group: false,
                        in_included_root: false,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );
    // Observer 2 sees `x.h` included inside `namespace legacy`: path=["legacy","legacy"], in_included_root=true.
    let b_obs2 = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/x.h".to_vec(),
            vec![
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![NamespaceOpening {
                        macro_placements: Vec::new(),
                        namespace_path: vec![b"legacy".to_vec(), b"legacy".to_vec()],
                        is_inline: false,
                        owned_macro: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 35,
                        close_offset: 36,
                        name: None,
                        members: vec![MemberUnit { lo: 19, hi: 34, key: k_m2 }],
                        barriers: Vec::new(),
                        has_skipped_group: false,
                        in_included_root: true,
                        unkeyed: Vec::new(),
                        unnamed: Vec::new(),
                    }],
                }
                .into_row(),
            ],
        ),
    );

    // Check both observer orders `[obs1, obs2]` and `[obs2, obs1]`.
    for items in [
        vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b_obs1]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b_obs2]))),
        ],
        vec![
            (d(0x20), Some(make_shard(d(0x20), true, vec![b_obs2]))),
            (d(0x10), Some(make_shard(d(0x10), true, vec![b_obs1]))),
        ],
    ] {
        let shards = VecShards { items };
        // AllMovers with disagreeing views -> refuse `include_split` pinning BOTH views' movers.
        let out = fold(
            &shards,
            &store,
            &NoFiles,
            &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
        )
        .unwrap();
        let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
        assert_eq!(fp.blocks[0].disposition, BlockDisposition::AllMovers);
        assert_eq!(fp.blocks[0].refusals.len(), 1);
        assert_eq!(fp.blocks[0].refusals[0].kind, BlockRefusalKind::IncludeSplit);
        assert_eq!(fp.blocks[0].refusals[0].pins, vec![k_m1, k_m2]);

        // Round 2: pin both movers -> AllStayers -> NO refusal!
        let mut opts2 = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts2.pins = fp.blocks[0].refusals[0].pins.clone();
        let out2 = fold(&shards, &store, &NoFiles, &mut opts2).unwrap();
        let fp2 = out2.file_parts.get(b"/src/x.h".as_slice()).unwrap();
        assert_eq!(fp2.blocks[0].disposition, BlockDisposition::AllStayers);
        assert!(fp2.blocks[0].refusals.is_empty(), "AllStayers must not refuse");
    }
}

/// WA3: an owned stay-set key not present in any `MembersFact` fails closed with `unit_unknown`.
#[test]
fn fold_wa3_unit_unknown_fails_closed_for_owned_stay_key() {
    let (k_known, k_ghost) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let b = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_ghost],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                members_row(&[k_known]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    let err = fold(
        &shards,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap_err();
    assert_eq!(err, FoldError::UnitUnknown { key: k_ghost, name: None });
    assert!(err.to_string().contains("unit_unknown"), "{err}");
}

/// WP-791: the end of a tie that no `MembersFact` holds. The class is pinned, the tie
/// carries its side over, and the run ends: the map wrote a tie to a unit that it did
/// not list. So the map may write one only to a unit under `--from`.
#[test]
fn fold_wp791_a_tie_to_a_unit_in_no_members_fact_ends_the_run() {
    let (class, other) = (d(1), d(2));
    let run = |members: &[Digest]| {
        let link = PrimaryLink { dependent: other, primary: class };
        let rows = vec![members_row(members), PrimariesFact { links: vec![link] }.into_row()];
        let mut store = BTreeMap::new();
        let b = put_blob(&mut store, &FactBlob::new(b"/src/a.h".to_vec(), rows));
        let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.pins = vec![class];
        fold(&shards, &store, &NoFiles, &mut opts)
    };
    let out = run(&[class, other]).unwrap();
    assert_eq!(out.stay_set.get(&other), Some(&[StayReason::S7Primary][..]));
    assert_eq!(run(&[class]).unwrap_err(), FoldError::UnitUnknown { key: other, name: None });
}

/// One opening of `/src/x.h` at offset 0 seen under `path`, with `members` at `(lo, hi, key)`.
fn x_opening(
    path: &[&str],
    in_included_root: bool,
    members: &[(u64, u64, Digest)],
) -> NamespaceOpening {
    NamespaceOpening {
        macro_placements: Vec::new(),
        namespace_path: path.iter().map(|c| c.as_bytes().to_vec()).collect(),
        is_inline: false,
        owned_macro: false,
        open_offset: 0,
        body_lo: 18,
        body_hi: 60,
        close_offset: 61,
        name: None,
        members: members.iter().map(|&(lo, hi, key)| MemberUnit { lo, hi, key }).collect(),
        barriers: Vec::new(),
        has_skipped_group: false,
        in_included_root,
        unkeyed: Vec::new(),
        unnamed: Vec::new(),
    }
}

/// FR4 MF3: a unit recorded only in `MembersFact.outside` (written at file scope with a
/// qualified name) has the accepted status `outside_opening`: staying, it is no longer
/// `unit_unknown`, and it adds no block.
#[test]
fn fold_fr4_outside_opening_unit_is_known() {
    let (k_known, k_outside) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let b = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/c.cpp".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_outside],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    openings: vec![x_opening(&["legacy"], false, &[(19, 30, k_known)])],
                    outside: vec![k_outside],
                }
                .into_row(),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    let out = fold(
        &shards,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(out.stay_set.get(&k_outside), Some(&[StayReason::S2DeclaredOnly][..]));
    let fp = out.file_parts.get(b"/src/c.cpp".as_slice()).unwrap();
    assert_eq!(fp.blocks.len(), 1);
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::AllMovers);
}

/// FR4 MF2: a view outside `--from` (`namespace other { #include "x.h" }`) is a view of the
/// block: with a view under `--from` it disagrees and refuses `include_split` unless the
/// block stays; alone it is no block of the migration.
#[test]
fn fold_fr4_view_outside_from() {
    let k_y = d(1);
    let mut store = BTreeMap::new();
    let b_from = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/x.h".to_vec(),
            vec![
                MembersFact {
                    openings: vec![x_opening(&["legacy"], false, &[(19, 30, k_y)])],
                    outside: Vec::new(),
                }
                .into_row(),
            ],
        ),
    );
    let b_other = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/x.h".to_vec(),
            vec![
                MembersFact {
                    openings: vec![x_opening(&["other", "legacy"], true, &[])],
                    outside: Vec::new(),
                }
                .into_row(),
            ],
        ),
    );
    let both = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b_from]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b_other]))),
        ],
    };
    let out = fold(
        &both,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert_eq!(fp.blocks[0].refusals.len(), 1);
    assert_eq!(fp.blocks[0].refusals[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(fp.blocks[0].refusals[0].pins, vec![k_y]);
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_y];
    let out = fold(&both, &store, &NoFiles, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::AllStayers);
    assert!(fp.blocks[0].refusals.is_empty());

    let alone =
        VecShards { items: vec![(d(0x20), Some(make_shard(d(0x20), true, vec![b_other])))] };
    let out = fold(
        &alone,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(out.file_parts.get(b"/src/x.h".as_slice()).is_none_or(|p| p.blocks.is_empty()));
}

/// FR4 MF1: one member text read as a stayer and as a mover (two inclusions of one header
/// in one TU, or two observers) with no `#include` or macro barrier to explain it: no wrap
/// splits one text, so it refuses `include_split` pinning the mover.
#[test]
fn fold_fr4_one_text_stayer_and_mover_refuses() {
    let (k_stay, k_move, k_other) = (d(1), d(2), d(3));
    let mut store = BTreeMap::new();
    let b = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/x.h".to_vec(),
            vec![
                MembersFact {
                    openings: vec![x_opening(
                        &["legacy"],
                        false,
                        &[(19, 30, k_stay), (19, 30, k_move), (31, 50, k_other)],
                    )],
                    outside: Vec::new(),
                }
                .into_row(),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    // The pre-image bytes a `Mixed` block needs: the opening, blank members, the close.
    let mut text = b"namespace legacy {".to_vec();
    text.resize(61, b' ');
    text.extend_from_slice(b"}\n");
    let files: BTreeMap<Vec<u8>, Vec<u8>> = [(b"/src/x.h".to_vec(), text)].into_iter().collect();
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_stay];
    let out = fold(&shards, &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    let r: Vec<_> =
        fp.blocks[0].refusals.iter().map(|r| (r.lo, r.hi, r.kind, r.pins.clone())).collect();
    // WP-252 (rule H-F): the span's stayer is in no run, so the root refuses
    // `stay_not_honoured` too, pinning its subtree movers.
    assert_eq!(
        r,
        vec![
            (0, 61, BlockRefusalKind::StayNotHonoured, vec![k_move, k_other]),
            (19, 30, BlockRefusalKind::IncludeSplit, vec![k_move]),
        ]
    );
    opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_stay, k_move];
    let out = fold(&shards, &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert!(fp.blocks[0].refusals.is_empty());
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::Mixed);
}

/// WA4 (`09` §4 S7): bidirectional "iff" propagation — when an explicit specialisation stays
/// by S2, its primary stays too, and sibling dependents (other specialisations / guides) follow.
#[test]
fn fold_wa4_s7_bidirectional_iff_propagation() {
    let (k_prim, k_spec_s2, k_partial, k_guide) = (d(1), d(2), d(3), d(4));
    let mut store = BTreeMap::new();
    let b = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/t.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_spec_s2],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                members_row(&[k_prim, k_spec_s2, k_partial, k_guide]),
                PrimariesFact {
                    links: vec![
                        PrimaryLink { dependent: k_spec_s2, primary: k_prim },
                        PrimaryLink { dependent: k_partial, primary: k_prim },
                        PrimaryLink { dependent: k_guide, primary: k_prim },
                    ],
                }
                .into_row(),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    let out = fold(
        &shards,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    // FR4 note: the S2 specialisation keeps only its own reason; S7 does not echo back to it.
    assert_eq!(out.stay_set.get(&k_spec_s2), Some(&[StayReason::S2DeclaredOnly][..]));
    assert_eq!(out.stay_set.get(&k_prim), Some(&[StayReason::S7Primary][..]));
    assert_eq!(out.stay_set.get(&k_partial), Some(&[StayReason::S7Primary][..]));
    assert_eq!(out.stay_set.get(&k_guide), Some(&[StayReason::S7Primary][..]));
}

/// MF-A: a nested block's `macro_body` refusal must be recorded on its root opening and pin
/// the root opening's subtree movers (never empty pins!), and suppress partial wraps.
#[test]
fn fold_mfa_nested_macro_body_refusal_pins_root_movers() {
    let (k_stay, k_move) = (d(1), d(2));
    let src = b"namespace legacy {\nOPEN_A\nvoid s();\nCLOSE_A\nstruct M {};\n}\n";
    let mut store = BTreeMap::new();
    let mut files = BTreeMap::new();
    files.insert(b"/src/mfa.h".to_vec(), src.to_vec());
    let b = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/mfa.h".to_vec(),
            vec![
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k_stay],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    outside: Vec::new(),
                    openings: vec![
                        NamespaceOpening {
                            macro_placements: Vec::new(),
                            namespace_path: vec![b"legacy".to_vec()],
                            is_inline: false,
                            owned_macro: false,
                            open_offset: 0,
                            body_lo: 18,
                            body_hi: 57,
                            close_offset: 58,
                            name: None,
                            members: vec![MemberUnit { lo: 44, hi: 56, key: k_move }],
                            barriers: Vec::new(),
                            has_skipped_group: false,
                            in_included_root: false,
                            unkeyed: Vec::new(),
                            unnamed: Vec::new(),
                        },
                        NamespaceOpening {
                            macro_placements: Vec::new(),
                            namespace_path: vec![b"legacy".to_vec(), b"a".to_vec()],
                            is_inline: false,
                            owned_macro: false,
                            open_offset: 19,
                            body_lo: 19, // macro-written opening brace!
                            body_hi: 43,
                            close_offset: 43, // macro-written closing brace!
                            name: None,
                            members: vec![MemberUnit { lo: 26, hi: 35, key: k_stay }],
                            barriers: Vec::new(),
                            has_skipped_group: false,
                            in_included_root: false,
                            unkeyed: Vec::new(),
                            unnamed: Vec::new(),
                        },
                    ],
                }
                .into_row(),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp = out.file_parts.get(b"/src/mfa.h".as_slice()).unwrap();
    assert_eq!(fp.blocks.len(), 2);
    // Refusal MUST be on the root block [0] with root span and non-empty pins `[k_move]`;
    // WP-252: rule H-F says `stay_not_honoured` beside it (the stayer is in no run).
    assert_eq!(fp.blocks[0].refusals.len(), 2);
    assert_eq!(fp.blocks[0].refusals[0].lo, 0);
    assert_eq!(fp.blocks[0].refusals[0].hi, 58);
    assert_eq!(fp.blocks[0].refusals[0].kind, BlockRefusalKind::MacroBody);
    assert_eq!(fp.blocks[0].refusals[0].pins, vec![k_move]);
    assert_eq!(fp.blocks[0].refusals[1].kind, BlockRefusalKind::StayNotHonoured);
    assert_eq!((fp.blocks[0].refusals[1].lo, fp.blocks[0].refusals[1].hi), (0, 58));
    assert_eq!(fp.blocks[0].refusals[1].pins, vec![k_move]);
    assert!(fp.blocks[0].runs.is_empty());
    // Nested block [1] has no empty-pin refusal and emits no wrap runs.
    assert!(fp.blocks[1].refusals.is_empty());
    assert!(fp.blocks[1].runs.is_empty());

    // Round 2: pinning `k_move` converges cleanly to `AllStayers` with zero refusals!
    let mut opts2 = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts2.pins = fp.blocks[0].refusals[0].pins.clone();
    let out2 = fold(&shards, &store, &files, &mut opts2).unwrap();
    let fp2 = out2.file_parts.get(b"/src/mfa.h".as_slice()).unwrap();
    assert_eq!(fp2.blocks[0].disposition, BlockDisposition::AllStayers);
    assert!(fp2.blocks[0].refusals.is_empty());
    assert!(fp2.blocks[1].refusals.is_empty());
}

/// MF-B: internal-linkage units with the same raw key in different files stay strictly
/// independent: read-only `dep/dep.h`'s S1 helper never pins owned `b.cpp`'s helper.
#[test]
fn fold_mfb_internal_linkage_scoped_by_declaring_file() {
    let raw_helper = d(42);
    let scoped_dep = local_unit_key(&raw_helper, b"/dep/dep.h");
    let scoped_b = local_unit_key(&raw_helper, b"/src/b.cpp");
    assert_ne!(scoped_dep, scoped_b);

    let mut store = BTreeMap::new();
    let b_dep = put_blob(
        &mut store,
        &FactBlob::new(
            b"/dep/dep.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: Vec::new(),
                    local: vec![OwnershipEntry {
                        key: raw_helper,
                        kind: KeyKind::Function,
                        dependency: true,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::helper()".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let b_owned = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/b.cpp".to_vec(),
            vec![
                OwnershipFact {
                    entities: Vec::new(),
                    local: vec![OwnershipEntry {
                        key: raw_helper,
                        kind: KeyKind::Function,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::helper()".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
                members_row(&[scoped_b]),
            ],
        ),
    );

    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b_dep]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b_owned]))),
        ],
    };
    let out = fold(
        &shards,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(out.stay_set.contains(&scoped_dep));
    assert!(
        !out.stay_set.contains(&scoped_b),
        "owned b.cpp helper must NOT be pinned by dep/dep.h"
    );
    assert!(out.stay_set.kept.is_empty());
    assert!(out.stay_set.local_kept.is_empty());
    let fp_b = out.file_parts.get(b"/src/b.cpp".as_slice()).unwrap();
    assert_eq!(fp_b.blocks[0].disposition, BlockDisposition::AllMovers);

    // Pinning `scoped_b` puts `(raw_helper, /src/b.cpp)` in `local_kept`, NOT `kept`.
    let mut opts_pin = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts_pin.pins = vec![scoped_b];
    let out_pin = fold(&shards, &store, &NoFiles, &mut opts_pin).unwrap();
    assert!(out_pin.stay_set.contains_local(&raw_helper, b"/src/b.cpp"));
    assert!(out_pin.stay_set.kept.is_empty());
    assert_eq!(
        out_pin.stay_set.local_kept,
        vec![LocalResident { key: raw_helper, file: b"/src/b.cpp".to_vec() }]
    );
    // Only the movers are listed (WP-571), and the pin leaves none.
    assert_eq!(out.local_movers, [(raw_helper, b"/src/b.cpp".to_vec())].into());
    assert!(out_pin.local_movers.is_empty());
}

/// SF-A: `ObserverErrors` prefers the shard's main input over a header location prefix
/// in the first error diagnostic.
#[test]
fn fold_sfa_observer_error_prefers_main_input_over_header_prefix() {
    let mut shard = Shard {
        observer: d(0x20),
        phase: Phase::Map,
        round: 0,
        outcome: Outcome {
            status: Status::Diagnosed,
            errors: 1,
            warnings: 0,
            message: "/dep/bad.h:1:11: use of undeclared identifier 'x'".to_owned(),
        },
        inputs: Some(vec![
            FileRef { path: b"/dep/bad.h".to_vec(), size: 10, content: d(1) },
            FileRef { path: b"/src/z.cpp".to_vec(), size: 20, content: d(2) },
        ]),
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
        facts: Some(Facts { rule: rule(), pp_complete: false, blobs: Vec::new() }),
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
    };
    let bytes = shard.to_bytes();
    let _ = &mut shard;
    // VecShards does not implement `observer_file`; fold MUST pick `/src/z.cpp`, not `/dep/bad.h`!
    let shards = VecShards { items: vec![(d(0x20), Some(bytes))] };
    let err = fold(
        &shards,
        &BTreeMap::new(),
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "observer /src/z.cpp has errors: /dep/bad.h:1:11: use of undeclared identifier 'x'"
    );
}

/// An opening of `/src/x.h` at `open..close` (body one byte inside each brace).
fn opening_at(
    path: &[&str],
    open: u64,
    body_lo: u64,
    body_hi: u64,
    members: &[(u64, u64, Digest)],
    skipped: bool,
) -> NamespaceOpening {
    NamespaceOpening {
        macro_placements: Vec::new(),
        namespace_path: path.iter().map(|c| c.as_bytes().to_vec()).collect(),
        is_inline: false,
        owned_macro: false,
        open_offset: open,
        body_lo,
        body_hi,
        close_offset: body_hi + 1,
        name: None,
        members: members.iter().map(|&(lo, hi, key)| MemberUnit { lo, hi, key }).collect(),
        barriers: Vec::new(),
        has_skipped_group: skipped,
        in_included_root: false,
        unkeyed: Vec::new(),
        unnamed: Vec::new(),
    }
}

fn x_blob(store: &mut BTreeMap<Digest, Vec<u8>>, openings: Vec<NamespaceOpening>) -> Digest {
    put_blob(
        store,
        &FactBlob::new(
            b"/src/x.h".to_vec(),
            vec![MembersFact { openings, outside: Vec::new() }.into_row()],
        ),
    )
}

fn blank_x(len: usize) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut text = b"namespace legacy {".to_vec();
    text.resize(len, b' ');
    text.extend_from_slice(b"}\n");
    [(b"/src/x.h".to_vec(), text)].into_iter().collect()
}

/// FR5 MF-E1 (WC1): reading A has `Y` (51..71) a direct member of the root; reading B has
/// the same text inside `namespace v2 {` (29) as `v2::Y`. With `Y` pinned the root refuses
/// `include_split` with its subtree's movers and no block writes a wrap; once those are
/// pinned the root and `v2` are kept whole although reading A holds a skipped group.
#[test]
fn fold_fr5_mfe1_nesting_split_refuses_at_root_and_converges() {
    let (k_y, k_inner, k_z) = (d(1), d(2), d(3));
    let mut store = BTreeMap::new();
    let a = x_blob(
        &mut store,
        vec![opening_at(&["legacy"], 0, 18, 110, &[(51, 71, k_y), (91, 103, k_z)], true)],
    );
    let b = x_blob(
        &mut store,
        vec![
            opening_at(&["legacy"], 0, 18, 110, &[(91, 103, k_z)], false),
            opening_at(&["legacy", "v2"], 29, 43, 75, &[(51, 71, k_inner)], false),
        ],
    );
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![a]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b]))),
        ],
    };
    let files = blank_x(110);
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_y];
    let out = fold(&shards, &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert_eq!(fp.blocks.len(), 2);
    let r: Vec<_> =
        fp.blocks[0].refusals.iter().map(|r| (r.lo, r.hi, r.kind, r.pins.clone())).collect();
    // WP-252: the stayer is in no run of the refused root; rule H-F says so beside.
    assert_eq!(
        r,
        vec![
            (0, 111, BlockRefusalKind::IncludeSplit, vec![k_inner, k_z]),
            (0, 111, BlockRefusalKind::StayNotHonoured, vec![k_inner, k_z]),
        ]
    );
    assert!(fp.blocks[1].refusals.is_empty());
    assert!(fp.blocks.iter().all(|b| b.runs.is_empty()), "no wrap in a refused root: {fp:?}");

    // Both readings pinned (the re-check's probe): the same refusal, then convergence.
    opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_y, k_inner];
    let out = fold(&shards, &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert_eq!(fp.blocks[0].refusals.len(), 2);
    assert_eq!(fp.blocks[0].refusals[0].pins, vec![k_z]);
    assert_eq!(fp.blocks[0].refusals[1].kind, BlockRefusalKind::StayNotHonoured);
    assert_eq!(fp.blocks[0].refusals[1].pins, vec![k_z]);
    assert!(fp.blocks.iter().all(|b| b.runs.is_empty()), "no wrap in a refused root: {fp:?}");
    opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_y, k_inner, k_z];
    let out = fold(&shards, &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    for b in &fp.blocks {
        assert_eq!(b.disposition, BlockDisposition::AllStayers, "{fp:?}");
        assert!(b.refusals.is_empty() && b.runs.is_empty(), "{fp:?}");
    }

    // Every reading moves the span. Until WP-193 package K2 this was harmless; now
    // reading A lexes `v2`'s extent (29..76, no skipped group recorded there) and
    // records no opening at 29, so the reading guard refuses at the root with the
    // subtree's movers (WA-K1's class: a reading that lexes an opening's extent
    // and records no opening there is not accounted).
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    let r: Vec<_> =
        fp.blocks[0].refusals.iter().map(|r| (r.lo, r.hi, r.kind, r.pins.clone())).collect();
    assert_eq!(r, vec![(0, 111, BlockRefusalKind::IncludeSplit, vec![k_y, k_inner, k_z])]);
    assert!(fp.blocks.iter().all(|b| b.runs.is_empty()), "{fp:?}");
    assert_eq!(
        out.counters.iter().find(|c| c.name == "m4.fold.unaccounted").map(|c| c.value),
        Some(1)
    );
}

/// FR5 MF-E1, the second shape: reading B opens `v2` (29) but records no member at the
/// stayer's span (a macro empty in that reading). A direct stayer of the root lying inside
/// an opening it does not belong to refuses at the root. A mover there whose `v2` holds
/// no stayer is harmless.
#[test]
fn fold_fr5_mfe1_stayer_inside_foreign_opening() {
    let (k_y, k_z) = (d(1), d(3));
    let mut store = BTreeMap::new();
    let a = x_blob(
        &mut store,
        vec![opening_at(&["legacy"], 0, 18, 110, &[(51, 71, k_y), (91, 103, k_z)], false)],
    );
    let b = x_blob(
        &mut store,
        vec![
            opening_at(&["legacy"], 0, 18, 110, &[(91, 103, k_z)], false),
            opening_at(&["legacy", "v2"], 29, 43, 75, &[], false),
        ],
    );
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![a]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b]))),
        ],
    };
    let files = blank_x(110);
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_y];
    let out = fold(&shards, &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert_eq!(fp.blocks[0].refusals.len(), 2, "{fp:?}");
    assert_eq!(fp.blocks[0].refusals[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(fp.blocks[0].refusals[0].pins, vec![k_z]);
    // WP-252: rule H-F beside it, with the same pins (the stayer `Y` is in no run).
    assert_eq!(fp.blocks[0].refusals[1].kind, BlockRefusalKind::StayNotHonoured);
    assert_eq!(fp.blocks[0].refusals[1].pins, vec![k_z]);
    assert!(fp.blocks.iter().all(|b| b.runs.is_empty()), "{fp:?}");

    // `Z` pinned, a mover at `Y`: harmless until WP-193 package K2. Now reading A
    // lexes `v2`'s extent and records no opening at 29: the reading guard refuses
    // `Mixed` at the root, pinning the subtree's mover.
    opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_z];
    let out = fold(&shards, &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::Mixed);
    let r: Vec<_> =
        fp.blocks[0].refusals.iter().map(|r| (r.lo, r.hi, r.kind, r.pins.clone())).collect();
    assert_eq!(
        r,
        vec![
            (0, 111, BlockRefusalKind::IncludeSplit, vec![k_y]),
            (0, 111, BlockRefusalKind::StayNotHonoured, vec![k_y]),
        ]
    );
    assert!(fp.blocks.iter().all(|b| b.runs.is_empty()), "{fp:?}");
}

/// FR5 SF-E1: a block whose views disagree and that holds no mover is kept as is
/// (`AllStayers`), not refused with an empty pin set: with no member (an empty
/// inclusion), and with every member pinned and a skipped group.
#[test]
fn fold_fr5_sfe1_no_mover_views_disagree_kept() {
    let k_y = d(1);
    let mut store = BTreeMap::new();
    let mut fs = x_opening(&["legacy"], false, &[]);
    fs.has_skipped_group = true;
    let a = x_blob(&mut store, vec![fs]);
    let b = x_blob(&mut store, vec![x_opening(&["other", "legacy"], true, &[])]);
    let c = x_blob(&mut store, vec![x_opening(&["legacy"], false, &[(19, 30, k_y)])]);
    for (blobs, pins) in [(vec![a, b], vec![]), (vec![c, b], vec![k_y]), (vec![a, c, b], vec![k_y])]
    {
        let items = blobs
            .iter()
            .enumerate()
            .map(|(i, bl)| {
                let o = d(0x10 + u8::try_from(i).unwrap());
                (o, Some(make_shard(o, true, vec![*bl])))
            })
            .collect();
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.pins = pins;
        let out = fold(&VecShards { items }, &store, &blank_x(61), &mut opts).unwrap();
        let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
        assert_eq!(fp.blocks[0].disposition, BlockDisposition::AllStayers, "{fp:?}");
        assert!(fp.blocks[0].refusals.is_empty(), "{fp:?}");
    }
}

/// FR5 (the class of SF-E1): a nested block's block-level refusal whose own pin set is
/// empty is recorded at the root with the root's subtree movers, so pinning converges.
#[test]
fn fold_fr5_empty_nested_refusal_escalates_to_root() {
    let (k_m, k_s) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let root = opening_at(&["legacy"], 0, 18, 110, &[(19, 28, k_m)], false);
    let inner = |p: &[&str], inc: bool| {
        let mut o = opening_at(p, 30, 44, 80, &[(50, 60, k_s)], false);
        o.in_included_root = inc;
        o
    };
    let a = x_blob(&mut store, vec![root.clone(), inner(&["legacy", "a"], false)]);
    let b = x_blob(&mut store, vec![root, inner(&["other", "legacy", "a"], true)]);
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![a]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b]))),
        ],
    };
    let files = blank_x(110);
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_s];
    let out = fold(&shards, &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    let r: Vec<_> =
        fp.blocks[0].refusals.iter().map(|r| (r.lo, r.hi, r.kind, r.pins.clone())).collect();
    // WP-252: the stayer `k_s` is in no run of the refused root, so rule H-F says so
    // beside the escalated refusal, with the same pins.
    assert_eq!(
        r,
        vec![
            (0, 111, BlockRefusalKind::IncludeSplit, vec![k_m]),
            (0, 111, BlockRefusalKind::StayNotHonoured, vec![k_m]),
        ],
        "{fp:?}"
    );
    assert!(fp.blocks[1].refusals.is_empty(), "{fp:?}");
    assert!(fp.blocks.iter().all(|b| b.runs.is_empty()), "{fp:?}");
    opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_s, k_m];
    let out = fold(&shards, &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    for b in &fp.blocks {
        assert_eq!(b.disposition, BlockDisposition::AllStayers, "{fp:?}");
        assert!(b.refusals.is_empty(), "{fp:?}");
    }
}

/// FR5 SF-E3 (`09` §7 U4 `friend_first_declaration`): a tie link with one end staying and
/// the other moving fails closed. The fold's S7 iff never produces one; this is the guard.
#[test]
fn fold_fr5_sfe3_tie_split_fails_closed() {
    let (k_class, k_friend, k_other) = (d(1), d(2), d(3));
    let ties: BTreeMap<Digest, BTreeSet<Digest>> =
        [(k_class, [k_friend].into_iter().collect())].into_iter().collect();
    let stay_class = |k: &Digest| *k == k_class;
    let err = check_ties(&ties, &stay_class).unwrap_err();
    assert!(
        matches!(err, FoldError::FriendFirstDeclaration { dependent, primary }
            if dependent == k_friend && primary == k_class),
        "{err:?}"
    );
    assert!(err.to_string().starts_with("fold: friend_first_declaration: "), "{err}");
    let stay_friend = |k: &Digest| *k == k_friend;
    assert!(check_ties(&ties, &stay_friend).is_err());
    assert!(check_ties(&ties, &|k: &Digest| *k == k_class || *k == k_friend).is_ok());
    assert!(check_ties(&ties, &|k: &Digest| *k == k_other).is_ok());
}

/// One owned (or dependency) program-wide entity named `name`.
fn owned(key: Digest, kind: KeyKind, name: &str, dependency: bool) -> OwnershipEntry {
    OwnershipEntry {
        key,
        kind,
        dependency,
        rebuilt_opening: false,
        is_unit: true,
        unit: None,
        designator: None,
        designator_known: true,
        name: name.to_owned(),
        namespace_path: vec![b"legacy".to_vec()],
    }
}

/// MF-F1 (FR6), the mirror of WA3: an owned mover that no `MembersFact` records (in an
/// opening or in `outside`) fails closed with `unit_unknown`, whatever its kind (SF-G2 and
/// SF-G3, FR7: a class, a function, a variable, a specialisation, a partial specialisation
/// or a deduction guide); recorded in `outside`, or a dependency, or no unit of its own
/// (`is_unit == false`: a member specialisation, whose unit is its class), it is not.
#[test]
fn fold_mff1_mover_unknown_fails_closed() {
    let (k_known, k_ghost) = (d(1), d(2));
    let fold_with =
        |ghost_kind: KeyKind, ghost_dep: bool, ghost_unit: bool, outside: Vec<Digest>| {
            let mut store = BTreeMap::new();
            let mut members = members_row(&[k_known]);
            if !outside.is_empty() {
                members = MembersFact {
                    openings: vec![x_opening(&["legacy"], false, &[(19, 30, k_known)])],
                    outside,
                }
                .into_row();
            }
            let b = put_blob(
                &mut store,
                &FactBlob::new(
                    b"/src/a.h".to_vec(),
                    vec![
                        OwnershipFact {
                            entities: vec![
                                owned(k_known, KeyKind::Class, "legacy::K", false),
                                OwnershipEntry {
                                    is_unit: ghost_unit,
                                    unit: None,
                                    ..owned(k_ghost, ghost_kind, "legacy::Y", ghost_dep)
                                },
                            ],
                            local: Vec::new(),
                        }
                        .into_row(),
                        members,
                    ],
                ),
            );
            let shards =
                VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
            fold(
                &shards,
                &store,
                &NoFiles,
                &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
            )
        };
    for kind in [
        KeyKind::Class,
        KeyKind::Function,
        KeyKind::Variable,
        KeyKind::Specialisation,
        KeyKind::PartialSpecialisation,
        KeyKind::DeductionGuide,
    ] {
        let err = fold_with(kind, false, true, Vec::new()).unwrap_err();
        assert_eq!(
            err,
            FoldError::MoverUnknown { key: k_ghost, name: Some("legacy::Y".to_owned()) },
            "{kind:?}"
        );
        assert!(err.to_string().contains("unit_unknown: owned moving unit legacy::Y"), "{err}");
        assert!(fold_with(kind, false, true, vec![k_ghost]).is_ok(), "{kind:?}");
        assert!(fold_with(kind, true, true, Vec::new()).is_ok(), "{kind:?}");
        assert!(fold_with(kind, false, false, Vec::new()).is_ok(), "{kind:?}");
    }
}

/// MF-F1 (FR6): an opening carrying a `foreign_opening` barrier (a namespace opened by one
/// included file and closed by another) refuses `include_split` at its root with the
/// root's subtree movers, also when the barrier is on a nested opening; once they are
/// pinned the root is kept whole.
#[test]
fn fold_mff1_foreign_opening_refuses_root() {
    let (k_m, k_n) = (d(1), d(2));
    for nested in [false, true] {
        let mut store = BTreeMap::new();
        let mut root = x_opening(&["legacy"], false, &[(19, 25, k_m)]);
        let mut openings = Vec::new();
        if nested {
            openings.push(NamespaceOpening {
                macro_placements: Vec::new(),
                namespace_path: vec![b"legacy".to_vec(), b"v2".to_vec()],
                is_inline: false,
                owned_macro: false,
                open_offset: 30,
                body_lo: 40,
                body_hi: 55,
                close_offset: 56,
                name: None,
                members: vec![MemberUnit { lo: 41, hi: 50, key: k_n }],
                barriers: vec![MemberBarrier { lo: 41, hi: 54, kind: BarrierKind::ForeignOpening }],
                has_skipped_group: false,
                in_included_root: false,
                unkeyed: Vec::new(),
                unnamed: Vec::new(),
            });
        } else {
            root.members.push(MemberUnit { lo: 30, hi: 50, key: k_n });
            root.barriers.push(MemberBarrier { lo: 30, hi: 50, kind: BarrierKind::ForeignOpening });
        }
        openings.insert(0, root);
        let b = put_blob(
            &mut store,
            &FactBlob::new(
                b"/src/x.h".to_vec(),
                vec![
                    OwnershipFact {
                        entities: vec![
                            owned(k_m, KeyKind::Class, "legacy::M", false),
                            owned(k_n, KeyKind::Class, "legacy::N", false),
                        ],
                        local: Vec::new(),
                    }
                    .into_row(),
                    MembersFact { openings, outside: Vec::new() }.into_row(),
                ],
            ),
        );
        let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
        let out = fold(
            &shards,
            &store,
            &NoFiles,
            &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
        )
        .unwrap();
        let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
        let root_b = fp.blocks.iter().find(|bl| bl.open_offset == 0).unwrap();
        assert_eq!(root_b.refusals.len(), 1, "nested={nested}: {:?}", fp.blocks);
        assert_eq!(root_b.refusals[0].kind, BlockRefusalKind::IncludeSplit);
        assert_eq!(root_b.refusals[0].pins, vec![k_m, k_n]);
        let mut opts2 = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts2.pins = root_b.refusals[0].pins.clone();
        let out2 = fold(&shards, &store, &NoFiles, &mut opts2).unwrap();
        let fp2 = out2.file_parts.get(b"/src/x.h".as_slice()).unwrap();
        assert!(fp2.blocks.iter().all(|bl| bl.disposition == BlockDisposition::AllStayers));
        assert!(fp2.blocks.iter().all(|bl| bl.refusals.is_empty()), "{:?}", fp2.blocks);
    }
}

/// SF-F1 (FR6): one opening whose bounds differ by reading (its close is in a conditional,
/// seen at two places) is a nesting split at its root when the root's subtree holds a
/// stayer: `include_split` is refused with its movers, never a hard error.
#[test]
fn fold_sff1_conflicting_bounds_split_at_root() {
    let (k_m, k_s) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let blob = |store: &mut BTreeMap<Digest, Vec<u8>>, body_hi: u64| {
        let mut o = x_opening(&["legacy"], false, &[(19, 25, k_m), (26, 33, k_s)]);
        o.body_hi = body_hi;
        o.close_offset = body_hi + 1;
        put_blob(
            store,
            &FactBlob::new(
                b"/src/x.h".to_vec(),
                vec![
                    OwnershipFact {
                        entities: vec![
                            owned(k_m, KeyKind::Class, "legacy::M", false),
                            owned(k_s, KeyKind::Class, "legacy::S", true),
                        ],
                        local: Vec::new(),
                    }
                    .into_row(),
                    MembersFact { openings: vec![o], outside: Vec::new() }.into_row(),
                ],
            ),
        )
    };
    let b1 = blob(&mut store, 40);
    let b2 = blob(&mut store, 50);
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b2]))),
        ],
    };
    let out = fold(
        &shards,
        &store,
        &blank_x(61),
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert_eq!(fp.blocks.len(), 1);
    assert_eq!(fp.blocks[0].close_offset, 51);
    assert_eq!(fp.blocks[0].refusals.len(), 2, "{:?}", fp.blocks);
    assert_eq!(fp.blocks[0].refusals[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(fp.blocks[0].refusals[0].pins, vec![k_m]);
    // WP-252: rule H-F beside it (the stayer `S` is in no run of the refused root).
    assert_eq!(fp.blocks[0].refusals[1].kind, BlockRefusalKind::StayNotHonoured);
    assert_eq!(fp.blocks[0].refusals[1].pins, vec![k_m]);
}

/// SF-I2 (WP-175 FR9): an entity no observer saw as its own unit, with the unit whose
/// text writes it recorded (`OwnershipEntry::unit`: an anonymous union's member `au`,
/// unit `U`), stays exactly when its unit does, whatever keeps the unit (S6 here, S3
/// through a policy naming the member, whose note the fold returns), and needs no
/// members entry of its own; with units on both sides the fold fails closed; one with no
/// recorded unit still fails `unit_unknown` when a policy names it.
#[test]
fn fold_sfi2_member_follows_its_unit() {
    let (k_union_a, k_union_b, k_member, k_other) = (d(1), d(2), d(3), d(4));
    let fold_with = |units: &[Digest], pins: Vec<Digest>, policy: &str| {
        let mut store = BTreeMap::new();
        let mut au = owned(k_member, KeyKind::Variable, "legacy::au", false);
        au.is_unit = false;
        au.unit = units.first().copied();
        let mut blobs = vec![put_blob(
            &mut store,
            &FactBlob::new(
                b"/src/a.h".to_vec(),
                vec![
                    OwnershipFact {
                        entities: vec![
                            owned(k_union_a, KeyKind::Class, "legacy::(anonymous union)", false),
                            owned(k_union_b, KeyKind::Class, "legacy::(anonymous union 2)", false),
                            au,
                            owned(k_other, KeyKind::Class, "legacy::K", false),
                        ],
                        local: Vec::new(),
                    }
                    .into_row(),
                    members_row(&[k_union_a, k_union_b, k_other]),
                ],
            ),
        )];
        if let Some(&second) = units.get(1) {
            // A second observer records `au` under another unit.
            let mut au = owned(k_member, KeyKind::Variable, "legacy::au", false);
            au.is_unit = false;
            au.unit = Some(second);
            blobs.push(put_blob(
                &mut store,
                &FactBlob::new(
                    b"/src/b.h".to_vec(),
                    vec![OwnershipFact { entities: vec![au], local: Vec::new() }.into_row()],
                ),
            ));
        }
        let shards = VecShards {
            items: blobs
                .iter()
                .enumerate()
                .map(|(i, &b)| {
                    let o = d(0x10 + i as u8);
                    (o, Some(make_shard(o, true, vec![b])))
                })
                .collect(),
        };
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.pins = pins;
        opts.policy = Policy::parse(policy).unwrap();
        fold(&shards, &store, &NoFiles, &mut opts)
    };
    // No policy, nothing pinned: all move, `au` with them (it is in no members fact).
    let out = fold_with(&[k_union_a], Vec::new(), "").unwrap();
    assert!(
        !out.stay_set.contains(&k_member) && !out.stay_set.contains(&k_union_a),
        "{:?}",
        out.stay_set
    );
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    // The union pinned (S6): `au` stays with it (S7), in `kept` as well.
    let out = fold_with(&[k_union_a], vec![k_union_a], "").unwrap();
    let reasons: Vec<StayReason> = out
        .stay_set
        .entries
        .iter()
        .find(|e| e.key == k_member)
        .map(|e| e.reasons.clone())
        .unwrap_or_default();
    assert_eq!(reasons, vec![StayReason::S7Primary], "{:?}", out.stay_set);
    assert!(out.stay_set.kept.contains(&k_member), "{:?}", out.stay_set);
    assert!(!out.stay_set.contains(&k_other), "{:?}", out.stay_set);
    // `stay legacy::au` applies to the union, and says so.
    let out = fold_with(&[k_union_a], Vec::new(), "stay legacy::au\n").unwrap();
    assert!(
        out.stay_set.contains(&k_union_a) && out.stay_set.contains(&k_member),
        "{:?}",
        out.stay_set
    );
    assert!(
        !out.stay_set.contains(&k_union_b) && !out.stay_set.contains(&k_other),
        "{:?}",
        out.stay_set
    );
    assert_eq!(
        out.notes,
        vec![
            "policy: stay legacy::au: `legacy::au` is a member of unit legacy::(anonymous union); \
             the policy applies to the unit"
                .to_owned()
        ]
    );
    // Two observers, two units: both follow a policy naming `au`; one of them pinned
    // alone splits the member's units, and the fold fails closed.
    let out = fold_with(&[k_union_a, k_union_b], Vec::new(), "stay legacy::au\n").unwrap();
    assert!(
        out.stay_set.contains(&k_union_a) && out.stay_set.contains(&k_union_b),
        "{:?}",
        out.stay_set
    );
    let err = fold_with(&[k_union_a, k_union_b], vec![k_union_a], "").unwrap_err();
    assert_eq!(err, FoldError::FriendFirstDeclaration { dependent: k_member, primary: k_union_b });
    // No unit recorded (a blob written before the field): the policy names the member
    // itself, which no members fact records.
    let err = fold_with(&[], Vec::new(), "stay legacy::au\n").unwrap_err();
    assert!(matches!(err, FoldError::UnitUnknown { key, .. } if key == k_member), "{err:?}");
}

/// WP-175 FR10: an opening whose `unkeyed` list is non-empty keeps its root's name. The
/// root refuses `unkeyed_unit` at its bounds pinning its subtree movers, whatever its
/// disposition (`AllMovers`, `Mixed`), and no block of it has runs; with no mover the
/// root is kept whole (also `Mixed` for a skipped group). Each fold notes the unit and
/// counts the root; another root of the same file is unaffected.
#[test]
fn fold_fr10_unkeyed_unit_pins_its_root() {
    let (k_a, k_b, k_in, k_c) = (d(1), d(2), d(3), d(4));
    let blob = |store: &mut BTreeMap<Digest, Vec<u8>>, skipped: bool| {
        let mut nested = opening_at(&["legacy", "in"], 29, 43, 75, &[(51, 71, k_in)], false);
        nested.unkeyed = vec![UnkeyedUnit {
            lo: 44,
            hi: 50,
            name: "legacy::in::rf".to_owned(),
            cause: "indeterminate: unaccounted key/cycle".to_owned(),
        }];
        x_blob(
            store,
            vec![
                opening_at(&["legacy"], 0, 18, 110, &[(20, 28, k_a), (91, 103, k_b)], skipped),
                nested,
                opening_at(&["legacy"], 120, 138, 160, &[(140, 150, k_c)], false),
            ],
        )
    };
    let mut store = BTreeMap::new();
    let plain = blob(&mut store, false);
    let skipped = blob(&mut store, true);
    let shards_of =
        |b: Digest| VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    let files = blank_x(170);
    let note = "block /src/x.h@0..111: refuse(unkeyed_unit): `legacy::in::rf` at 44..50 has no \
                unit key (indeterminate: unaccounted key/cycle); the block keeps its name";
    let refusals = |out: &FoldOutput| -> Vec<(u64, u64, BlockRefusalKind, Vec<Digest>)> {
        let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
        assert!(fp.blocks[..2].iter().all(|b| b.runs.is_empty()), "no wrap in the root: {fp:?}");
        assert!(fp.blocks[2].refusals.is_empty(), "the other root is unaffected: {fp:?}");
        assert!(fp.blocks[1].refusals.is_empty(), "{fp:?}");
        fp.blocks[0].refusals.iter().map(|r| (r.lo, r.hi, r.kind, r.pins.clone())).collect()
    };
    let disps = |out: &FoldOutput| -> Vec<BlockDisposition> {
        out.file_parts[b"/src/x.h".as_slice()].blocks.iter().map(|b| b.disposition).collect()
    };
    let uku = BlockRefusalKind::UnkeyedUnit;
    let snh = BlockRefusalKind::StayNotHonoured;
    for (pins, want) in [
        // `AllMovers`: every subtree mover pinned.
        (vec![], vec![(0, 111, uku, vec![k_a, k_b, k_in])]),
        // `Mixed` (a stayer by pin): the remaining movers pinned; the stayer is in no
        // run of the refused root, so rule H-F says so beside it (WP-252).
        (vec![k_a], vec![(0, 111, uku, vec![k_b, k_in]), (0, 111, snh, vec![k_b, k_in])]),
        (vec![k_in], vec![(0, 111, uku, vec![k_a, k_b]), (0, 111, snh, vec![k_a, k_b])]),
        // Converged: no mover, nothing to refuse, kept whole.
        (vec![k_a, k_b, k_in], vec![]),
    ] {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.pins.clone_from(&pins);
        let out = fold(&shards_of(plain), &store, &files, &mut opts).unwrap();
        assert_eq!(refusals(&out), want, "pins {pins:?}");
        assert_eq!(out.unkeyed_blocks, 1);
        assert_eq!(out.notes, vec![note.to_owned()]);
        let d = disps(&out);
        assert_eq!(d[2], BlockDisposition::AllMovers, "{d:?}");
        if want.is_empty() {
            assert_eq!(d[..2], [BlockDisposition::AllStayers; 2], "{d:?}");
        }
    }
    // A skipped group and no mover: `Mixed` would rename the root; it is kept whole.
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_a, k_b, k_in];
    let out = fold(&shards_of(skipped), &store, &files, &mut opts).unwrap();
    assert_eq!(refusals(&out), vec![]);
    assert_eq!(disps(&out)[..2], [BlockDisposition::AllStayers; 2]);
    assert_eq!(out.unkeyed_blocks, 1);
    // No `unkeyed` entry: no note, no count.
    let mut store2 = BTreeMap::new();
    let keyed_only =
        x_blob(&mut store2, vec![opening_at(&["legacy"], 0, 18, 110, &[(20, 28, k_a)], false)]);
    let out = fold(
        &shards_of(keyed_only),
        &store2,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(out.notes.is_empty() && out.unkeyed_blocks == 0, "{:?}", out.notes);
}

// ---------------------------------------------------------------------------
// WP-224 & 224r: designators, single-unit label/prefix ambiguity, `@<hex>` prefixes

fn desig_ident(scope: &[(&str, bool)], ident: &str, how: DesignatorHow) -> Designator {
    Designator {
        scope: scope
            .iter()
            .map(|&(s, inl)| {
                if s.is_empty() {
                    ScopeSeg::unnamed(inl)
                } else {
                    ScopeSeg::named(s.as_bytes().to_vec(), inl)
                }
            })
            .collect(),
        name: Name::Identifier(ident.as_bytes().to_vec()),
        spelling: ident.as_bytes().to_vec(),
        how,
    }
}

fn desig_op(scope: &[(&str, bool)], op: u64, spelling: &str) -> Designator {
    Designator {
        scope: scope
            .iter()
            .map(|&(s, inl)| {
                if s.is_empty() {
                    ScopeSeg::unnamed(inl)
                } else {
                    ScopeSeg::named(s.as_bytes().to_vec(), inl)
                }
            })
            .collect(),
        name: Name::Operator(op),
        spelling: spelling.as_bytes().to_vec(),
        how: DesignatorHow::Declared,
    }
}

/// WP-224: a label target matching >= 2 units fails with `PolicyAmbiguous`, naming every
/// matching unit with its 64-digit unit id and `@<key>` hint; `@<key>` binds exactly one
/// unit (program-wide or TU-local); unknown `@<key>` fails with `PolicyNamesNothing`; a name
/// target binds every entity of that name with a multi-unit note and `FoldOutput::bindings`;
/// a unique label still binds one.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers label, template-arg label, TU-local, name target, and @key cases"
)]
fn fold_wp224_ambiguous_full_name_refused_and_key_disambiguation() {
    let (k1, k2, k_uniq, k_s1, k_s2, k_loc_raw) = (d(1), d(2), d(3), d(4), d(5), d(6));
    let loc_a = local_unit_key(&k_loc_raw, b"/src/a.cpp");
    let loc_b = local_unit_key(&k_loc_raw, b"/src/b.cpp");

    let mut store = BTreeMap::new();
    let b_h = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/h.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k1,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", false)],
                                "use",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "legacy::use(TS<L>)".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k2,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", false)],
                                "use",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "legacy::use(TS<L>)".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k_uniq,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", false)],
                                "uniq",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "legacy::uniq(int)".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k_s1,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", false)],
                                "TS",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "legacy::TS<L>".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k_s2,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", false)],
                                "TS",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "legacy::TS<L>".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k1, k2, k_uniq, k_s1, k_s2]),
            ],
        ),
    );
    let b_a = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.cpp".to_vec(),
            vec![
                OwnershipFact {
                    entities: Vec::new(),
                    local: vec![OwnershipEntry {
                        key: k_loc_raw,
                        kind: KeyKind::Function,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: Some(desig_ident(
                            &[("legacy", false)],
                            "helper",
                            DesignatorHow::Declared,
                        )),
                        designator_known: true,
                        name: "legacy::helper(int)".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
                members_row(&[loc_a]),
            ],
        ),
    );
    let b_b = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/b.cpp".to_vec(),
            vec![
                OwnershipFact {
                    entities: Vec::new(),
                    local: vec![OwnershipEntry {
                        key: k_loc_raw,
                        kind: KeyKind::Function,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: Some(desig_ident(
                            &[("legacy", false)],
                            "helper",
                            DesignatorHow::Declared,
                        )),
                        designator_known: true,
                        name: "legacy::helper(int)".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
                members_row(&[loc_b]),
            ],
        ),
    );
    let mut blobs = vec![b_h, b_a, b_b];
    blobs.sort();
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, blobs)))] };
    let mut files = BTreeMap::new();
    files.insert(b"/src/h.h".to_vec(), vec![b' '; 2048]);
    files.insert(b"/src/a.cpp".to_vec(), vec![b' '; 2048]);
    files.insert(b"/src/b.cpp".to_vec(), vec![b' '; 2048]);

    let run = |pol: &str| {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(pol).unwrap();
        fold(&shards, &store, &files, &mut opts)
    };

    // 1. Ambiguous label target -> refused with exact 64-digit message (kills M1).
    let err = run("stay legacy::use(TS<L>)\n").unwrap_err();
    assert_eq!(
        err,
        FoldError::PolicyAmbiguous {
            entry: PolicyEntry { kind: PolicyKind::Stay, target: "legacy::use(TS<L>)".to_owned() },
            matches: vec![
                PolicyMatch { key: k1, name: "legacy::use(TS<L>)".to_owned() },
                PolicyMatch { key: k2, name: "legacy::use(TS<L>)".to_owned() },
            ],
        }
    );
    assert_eq!(
        err.to_string(),
        format!(
            "policy: stay legacy::use(TS<L>) is ambiguous: matches 2 units:\n  legacy::use(TS<L>) (@{k1})\n  legacy::use(TS<L>) (@{k2})\ndisambiguate with `stay @<key>`"
        )
    );

    // 2. `@<key>` disambiguation pins exactly the named unit, never both.
    let out1 = run(&format!("stay @{k1}\n")).unwrap();
    assert_eq!(out1.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert!(!out1.stay_set.contains(&k2));
    assert_eq!(
        out1.bindings,
        vec![PolicyBinding {
            entry: PolicyEntry { kind: PolicyKind::Stay, target: format!("@{k1}") },
            form: PolicyTargetForm::Key,
            units: vec![k1],
        }]
    );

    let out2 = run(&format!("stay @{k2}\n")).unwrap();
    assert!(!out2.stay_set.contains(&k1));
    assert_eq!(out2.stay_set.get(&k2), Some(&[StayReason::S3Policy][..]));

    let out_both = run(&format!("stay @{k1}\nstay @{k2}\n")).unwrap();
    assert_eq!(out_both.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out_both.stay_set.get(&k2), Some(&[StayReason::S3Policy][..]));

    // 3. Name target binds the whole set with a multi-unit note and `Name` binding (kills M2).
    let out_base = run("stay legacy::use\n").unwrap();
    assert_eq!(out_base.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out_base.stay_set.get(&k2), Some(&[StayReason::S3Policy][..]));
    assert_eq!(
        out_base.bindings,
        vec![PolicyBinding {
            entry: PolicyEntry { kind: PolicyKind::Stay, target: "legacy::use".to_owned() },
            form: PolicyTargetForm::Name,
            units: vec![k1, k2],
        }]
    );
    assert!(
        out_base.notes.iter().any(|n| n.starts_with("policy: stay legacy::use binds 2 units:")),
        "{:?}",
        out_base.notes
    );

    // 4. Unique label still binds one.
    let out_uniq = run("stay legacy::uniq(int)\n").unwrap();
    assert_eq!(out_uniq.stay_set.get(&k_uniq), Some(&[StayReason::S3Policy][..]));
    assert!(!out_uniq.stay_set.contains(&k1));
    assert_eq!(out_uniq.bindings[0].form, PolicyTargetForm::Label);

    // 5. Template-arg-only label (`legacy::TS<L>`) -> refused.
    let err_spec = run("stay legacy::TS<L>\n").unwrap_err();
    assert_eq!(
        err_spec.to_string(),
        format!(
            "policy: stay legacy::TS<L> is ambiguous: matches 2 units:\n  legacy::TS<L> (@{k_s1})\n  legacy::TS<L> (@{k_s2})\ndisambiguate with `stay @<key>`"
        )
    );
    let out_spec1 = run(&format!("stay @{k_s1}\n")).unwrap();
    assert_eq!(out_spec1.stay_set.get(&k_s1), Some(&[StayReason::S3Policy][..]));
    assert!(!out_spec1.stay_set.contains(&k_s2));

    // 6. TU-local colliding labels across two files -> refused; `@<unit-id>` pins one.
    let err_loc = run("stay legacy::helper(int)\n").unwrap_err();
    let (lo, hi) = if loc_a < loc_b { (loc_a, loc_b) } else { (loc_b, loc_a) };
    assert_eq!(
        err_loc.to_string(),
        format!(
            "policy: stay legacy::helper(int) is ambiguous: matches 2 units:\n  legacy::helper(int) (@{lo})\n  legacy::helper(int) (@{hi})\ndisambiguate with `stay @<key>`"
        )
    );
    let out_loc_a = run(&format!("stay @{loc_a}\n")).unwrap();
    assert_eq!(out_loc_a.stay_set.get(&loc_a), Some(&[StayReason::S3Policy][..]));
    assert!(!out_loc_a.stay_set.contains(&loc_b));

    // 7. Unknown `@<key>` fails closed with `PolicyNamesNothing` (kills M5).
    let k_missing = d(0xee);
    let err_miss_stay = run(&format!("stay @{k_missing}\n")).unwrap_err();
    assert!(matches!(err_miss_stay, FoldError::PolicyNamesNothing { .. }));
    assert_eq!(err_miss_stay.to_string(), format!("policy: stay @{k_missing} names no entity"));

    let err_miss_moves = run(&format!("moves @{k_missing}\n")).unwrap_err();
    assert!(matches!(err_miss_moves, FoldError::PolicyNamesNothing { .. }));
    assert_eq!(err_miss_moves.to_string(), format!("policy: moves @{k_missing} names no entity"));

    // 8. WP-980: a judged run's pins are answered by the same lookup. A refused name binds
    // nothing.
    let judged = |on: bool| {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.pins = vec![k1, k_uniq, loc_a];
        (opts.physical_only, opts.judged_pins) = (true, on);
        fold(&shards, &store, &files, &mut opts).unwrap().pin_names
    };
    let by_id = PinNames { by_name: None, by_id: true };
    let target = "legacy::uniq(int)".to_owned();
    let entry = PolicyEntry { kind: PolicyKind::Stay, target };
    let uniq = PinNames { by_name: Some((entry, BTreeSet::from([k_uniq]))), by_id: true };
    let expected = [(k1, by_id.clone()), (k_uniq, uniq), (loc_a, by_id)];
    assert_eq!(judged(true), BTreeMap::from(expected));
    assert_eq!(judged(false), BTreeMap::new());
}

/// WP-224: `moves` has the same label ambiguity guard and `@<key>` disambiguation, and
/// interacts cleanly with `stay @<key>` + `moves <name>` / `moves @<key>`.
#[test]
fn fold_wp224_moves_ambiguity_and_stay_moves_interaction() {
    let (k1, k2) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let b = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/h.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k1,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", false)],
                                "use",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "legacy::use(TS<L>)".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k2,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", false)],
                                "use",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "legacy::use(TS<L>)".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                DefinedFact {
                    defined: Vec::new(),
                    declared_only: vec![k1, k2],
                    declared_only_members: Vec::new(),
                }
                .into_row(),
                members_row(&[k1, k2]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    let mut files = BTreeMap::new();
    files.insert(b"/src/h.h".to_vec(), vec![b' '; 2048]);

    let run = |pol: &str| {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(pol).unwrap();
        fold(&shards, &store, &files, &mut opts)
    };

    // Baseline: both declared-only -> both held by S2.
    let base = run("").unwrap();
    assert_eq!(base.stay_set.get(&k1), Some(&[StayReason::S2DeclaredOnly][..]));
    assert_eq!(base.stay_set.get(&k2), Some(&[StayReason::S2DeclaredOnly][..]));

    // Ambiguous label `moves` -> refused, suggests `moves @<key>`.
    let err = run("moves legacy::use(TS<L>)\n").unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "policy: moves legacy::use(TS<L>) is ambiguous: matches 2 units:\n  legacy::use(TS<L>) (@{k1})\n  legacy::use(TS<L>) (@{k2})\ndisambiguate with `moves @<key>`"
        )
    );

    // `moves @<k1>` releases only `k1`; `k2` remains S2.
    let out1 = run(&format!("moves @{k1}\n")).unwrap();
    assert!(!out1.stay_set.contains(&k1));
    assert_eq!(out1.stay_set.get(&k2), Some(&[StayReason::S2DeclaredOnly][..]));

    // `moves @<k2>` releases only `k2`; `k1` remains S2.
    let out2 = run(&format!("moves @{k2}\n")).unwrap();
    assert_eq!(out2.stay_set.get(&k1), Some(&[StayReason::S2DeclaredOnly][..]));
    assert!(!out2.stay_set.contains(&k2));

    // Name target `moves legacy::use` releases both.
    let out_base = run("moves legacy::use\n").unwrap();
    assert!(!out_base.stay_set.contains(&k1));
    assert!(!out_base.stay_set.contains(&k2));

    // `moves legacy::use` + `stay @<k1>`: `k2` moves, `k1` stays via S3 (not S2).
    let out_mix = run(&format!("moves legacy::use\nstay @{k1}\n")).unwrap();
    assert_eq!(out_mix.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert!(!out_mix.stay_set.contains(&k2));

    // `moves @<k1>` + `stay @<k1>`: `moves` overrides S2 only; `stay` S3 still holds `k1`.
    let out_same = run(&format!("moves @{k1}\nstay @{k1}\n")).unwrap();
    assert_eq!(out_same.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out_same.stay_set.get(&k2), Some(&[StayReason::S2DeclaredOnly][..]));
}

/// WP-224 edge cases: operator names (`operator<`, `operator()`, `operator<=>`) and
/// `(anonymous namespace)::f` resolve by `Designator` for name targets and by label
/// for single-unit targets.
#[test]
fn fold_wp224_operator_and_anon_namespace_base_vs_full() {
    let keys: Vec<Digest> = (1u8..=14).map(d).collect();
    let d_lt = desig_op(&[("legacy", false)], 1, "operator<");
    let d_call = desig_op(&[("legacy", false)], 2, "operator()");
    let d_sp = desig_op(&[("legacy", false)], 3, "operator<=>");
    let d_anon = desig_ident(&[("legacy", false), ("", false)], "f", DesignatorHow::Declared);
    let entries = vec![
        (keys[0], "legacy::operator<(A, A)", &d_lt),
        (keys[1], "legacy::operator<(B, B)", &d_lt),
        (keys[2], "legacy::operator<(TS<L>, TS<L>)", &d_lt),
        (keys[3], "legacy::operator<(TS<L>, TS<L>)", &d_lt),
        (keys[4], "legacy::operator()(int)", &d_call),
        (keys[5], "legacy::operator()(double)", &d_call),
        (keys[6], "legacy::operator()(TS<L>)", &d_call),
        (keys[7], "legacy::operator()(TS<L>)", &d_call),
        (keys[8], "legacy::operator<=>(A, A)", &d_sp),
        (keys[9], "legacy::operator<=>(B, B)", &d_sp),
        (keys[10], "legacy::(anonymous namespace)::f(int)", &d_anon),
        (keys[11], "legacy::(anonymous namespace)::f(double)", &d_anon),
        (keys[12], "legacy::(anonymous namespace)::f(TS<L>)", &d_anon),
        (keys[13], "legacy::(anonymous namespace)::f(TS<L>)", &d_anon),
    ];
    let own: Vec<OwnershipEntry> = entries
        .iter()
        .map(|&(key, name, desig)| OwnershipEntry {
            key,
            kind: KeyKind::Function,
            dependency: false,
            rebuilt_opening: false,
            is_unit: true,
            unit: None,
            designator: Some(desig.clone()),
            designator_known: true,
            name: name.to_owned(),
            namespace_path: vec![b"legacy".to_vec()],
        })
        .collect();
    let mut store = BTreeMap::new();
    let b = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/h.h".to_vec(),
            vec![OwnershipFact { entities: own, local: Vec::new() }.into_row(), members_row(&keys)],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    let mut files = BTreeMap::new();
    files.insert(b"/src/h.h".to_vec(), vec![b' '; 2048]);

    let run = |pol: &str| {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(pol).unwrap();
        fold(&shards, &store, &files, &mut opts)
    };

    // Name targets bind their entire designator sets.
    let out_lt = run("stay legacy::operator<\n").unwrap();
    for &k in &keys[0..4] {
        assert_eq!(out_lt.stay_set.get(&k), Some(&[StayReason::S3Policy][..]));
    }
    assert!(!out_lt.stay_set.contains(&keys[4]));

    let out_call = run("stay legacy::operator()\n").unwrap();
    for &k in &keys[4..8] {
        assert_eq!(out_call.stay_set.get(&k), Some(&[StayReason::S3Policy][..]));
    }
    assert!(!out_call.stay_set.contains(&keys[0]));

    let out_sp = run("stay legacy::operator<=>\n").unwrap();
    assert_eq!(out_sp.stay_set.get(&keys[8]), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out_sp.stay_set.get(&keys[9]), Some(&[StayReason::S3Policy][..]));

    let out_anon = run("stay legacy::(anonymous namespace)::f\n").unwrap();
    for &k in &keys[10..14] {
        assert_eq!(out_anon.stay_set.get(&k), Some(&[StayReason::S3Policy][..]));
    }
    assert!(!out_anon.stay_set.contains(&keys[0]));

    // Unique labels bind exactly one.
    let out_u1 = run("stay legacy::operator<(A, A)\n").unwrap();
    assert_eq!(out_u1.stay_set.entries.len(), 1);
    assert!(out_u1.stay_set.contains(&keys[0]));

    let out_u2 = run("stay legacy::operator()(int)\n").unwrap();
    assert_eq!(out_u2.stay_set.entries.len(), 1);
    assert!(out_u2.stay_set.contains(&keys[4]));

    let out_u3 = run("stay legacy::(anonymous namespace)::f(int)\n").unwrap();
    assert_eq!(out_u3.stay_set.entries.len(), 1);
    assert!(out_u3.stay_set.contains(&keys[10]));

    // Colliding labels are refused as `PolicyAmbiguous`.
    for (pol, want_k1, want_k2) in [
        ("stay legacy::operator<(TS<L>, TS<L>)\n", keys[2], keys[3]),
        ("stay legacy::operator()(TS<L>)\n", keys[6], keys[7]),
        ("stay legacy::(anonymous namespace)::f(TS<L>)\n", keys[12], keys[13]),
    ] {
        let err = run(pol).unwrap_err();
        match &err {
            FoldError::PolicyAmbiguous { matches, .. } => {
                let got: Vec<Digest> = matches.iter().map(|m| m.key).collect();
                assert_eq!(got, vec![want_k1, want_k2], "{err}");
            }
            other => panic!("expected PolicyAmbiguous for `{pol}`, got {other:?}"),
        }
    }
}

/// F4 (`224r` §2): `@<16..=64 hex>` resolves uniquely, refuses an ambiguous prefix with
/// full 64-digit unit ids (kills U1), and refuses an unknown prefix with `PolicyNamesNothing`.
#[test]
fn fold_wp224_key_prefix_unique_ambiguous_unknown() {
    let mut b1 = [0x42u8; 32];
    let mut b2 = [0x42u8; 32];
    b1[8] = 0x11;
    b2[8] = 0x22;
    let k1 = Digest(b1);
    let k2 = Digest(b2);
    let k3 = d(0x99);

    let mut store = BTreeMap::new();
    let blob = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/h.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        owned(k1, KeyKind::Class, "legacy::A", false),
                        owned(k2, KeyKind::Class, "legacy::B", false),
                        owned(k3, KeyKind::Class, "legacy::C", false),
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k1, k2, k3]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob])))] };
    let mut files = BTreeMap::new();
    files.insert(b"/src/h.h".to_vec(), vec![b' '; 2048]);

    let run = |pol: &str| {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(pol).unwrap();
        fold(&shards, &store, &files, &mut opts)
    };

    let h1 = k1.to_string();
    let h2 = k2.to_string();
    let h3 = k3.to_string();

    // Unique 16-digit prefix binds k3.
    let out3 = run(&format!("stay @{}\n", &h3[..16])).unwrap();
    assert_eq!(out3.stay_set.get(&k3), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out3.stay_set.entries.len(), 1);
    assert_eq!(out3.bindings[0].form, PolicyTargetForm::Key);
    assert_eq!(out3.bindings[0].units, vec![k3]);

    // Unique 18-digit prefix distinguishes k1 from k2.
    let out1 = run(&format!("stay @{}\n", &h1[..18])).unwrap();
    assert_eq!(out1.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert!(!out1.stay_set.contains(&k2));

    // Shared 16-digit prefix of k1 and k2 -> `PolicyAmbiguous` listing full 64-digit ids.
    let err = run(&format!("stay @{}\n", &h1[..16])).unwrap_err();
    match &err {
        FoldError::PolicyAmbiguous { matches, .. } => {
            let ids: Vec<Digest> = matches.iter().map(|m| m.key).collect();
            assert_eq!(ids, vec![k1, k2]);
            let msg = err.to_string();
            assert!(msg.contains(&format!("@{h1}")), "{msg}");
            assert!(msg.contains(&format!("@{h2}")), "{msg}");
        }
        other => panic!("expected PolicyAmbiguous, got {other:?}"),
    }

    // Unknown 16-digit prefix -> `PolicyNamesNothing`.
    let err = run("stay @0123456789abcdef\n").unwrap_err();
    assert!(matches!(err, FoldError::PolicyNamesNothing { .. }), "{err:?}");
}

/// F4 (`224r` §2): `@<raw KeyId>` of a TU-local unit NEVER binds; it fails with
/// `PolicyNamesNothing` whose message lists the TU-local unit ids and files (kills U2).
#[test]
fn fold_wp224_raw_keyid_of_tu_local_names_nothing_with_hint() {
    let raw = d(0x77);
    let loc_a = local_unit_key(&raw, b"/src/a.cpp");
    let loc_b = local_unit_key(&raw, b"/src/b.cpp");

    let mut store = BTreeMap::new();
    let b_a = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.cpp".to_vec(),
            vec![
                OwnershipFact {
                    entities: Vec::new(),
                    local: vec![owned(raw, KeyKind::Variable, "legacy::counter", false)],
                }
                .into_row(),
                members_row(&[loc_a]),
            ],
        ),
    );
    let b_b = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/b.cpp".to_vec(),
            vec![
                OwnershipFact {
                    entities: Vec::new(),
                    local: vec![owned(raw, KeyKind::Variable, "legacy::counter", false)],
                }
                .into_row(),
                members_row(&[loc_b]),
            ],
        ),
    );
    let mut blobs = vec![b_a, b_b];
    blobs.sort();
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, blobs)))] };
    let mut files = BTreeMap::new();
    files.insert(b"/src/a.cpp".to_vec(), vec![b' '; 2048]);
    files.insert(b"/src/b.cpp".to_vec(), vec![b' '; 2048]);

    let run = |pol: &str| {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(pol).unwrap();
        fold(&shards, &store, &files, &mut opts)
    };

    // Full raw KeyId and 16-digit prefix of raw KeyId both fail `PolicyNamesNothing` with hint.
    let raw_hex = raw.to_string();
    for prefix in [raw_hex.as_str(), &raw_hex[..16]] {
        let err = run(&format!("stay @{prefix}\n")).unwrap_err();
        assert!(matches!(err, FoldError::PolicyNamesNothing { .. }), "{err:?}");
        let msg = err.to_string();
        assert!(msg.contains(&format!("@{loc_a}")), "{msg}");
        assert!(msg.contains(&format!("@{loc_b}")), "{msg}");
        assert!(msg.contains("/src/a.cpp"), "{msg}");
        assert!(msg.contains("/src/b.cpp"), "{msg}");
    }

    // By unit-id prefix (16 digits), each TU-local unit binds cleanly on its own.
    let loc_a_hex = loc_a.to_string();
    let out_a = run(&format!("stay @{}\n", &loc_a_hex[..16])).unwrap();
    assert_eq!(out_a.stay_set.get(&loc_a), Some(&[StayReason::S3Policy][..]));
    assert!(!out_a.stay_set.contains(&loc_b));
}

/// F6a (`224r` §3): two distinct non-unit entities sharing a label that map to the SAME
/// enclosing unit via SF-I2 are ONE distinct unit, NOT `PolicyAmbiguous` (kills D5).
#[test]
fn fold_wp224_two_members_of_one_unit_not_ambiguous() {
    let (u_class, m1, m2) = (d(1), d(2), d(3));
    let mut store = BTreeMap::new();
    let blob = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/h.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        owned(u_class, KeyKind::Class, "legacy::S", false),
                        OwnershipEntry {
                            key: m1,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: false,
                            unit: Some(u_class),
                            designator: None,
                            designator_known: true,
                            name: "legacy::S::m(TS<L>)".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: m2,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: false,
                            unit: Some(u_class),
                            designator: None,
                            designator_known: true,
                            name: "legacy::S::m(TS<L>)".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[u_class]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse("stay legacy::S::m(TS<L>)\n").unwrap();
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert_eq!(out.stay_set.get(&u_class), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.bindings[0].form, PolicyTargetForm::Label);
    assert_eq!(out.bindings[0].units, vec![u_class]);
}

/// `224r` §1.3 step 4: if a target hits a non-empty designator set `N` AND also hits a
/// label `L` containing a unit not in `N` (`L ⊄ N`), the fold refuses `PolicyAmbiguous`
/// naming all units in `N ∪ L` (kills D6 and D7).
#[test]
fn fold_label_of_one_entity_equal_to_name_of_another_refused() {
    let (k_named, k_label_only) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let blob = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/h.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k_named,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", false)],
                                "foo",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "legacy::foo(int)".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        // No designator (e.g. a using-declaration), whose display label is `legacy::foo`.
                        OwnershipEntry {
                            key: k_label_only,
                            kind: KeyKind::UsingDeclaration,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "legacy::foo".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k_named, k_label_only]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse("stay legacy::foo\n").unwrap();
    let err = fold(&shards, &store, &NoFiles, &mut opts).unwrap_err();
    match &err {
        FoldError::PolicyAmbiguous { matches, .. } => {
            let ids: Vec<Digest> = matches.iter().map(|m| m.key).collect();
            assert_eq!(ids, vec![k_named, k_label_only], "{err}");
        }
        other => panic!("expected PolicyAmbiguous for L not subset of N, got {other:?}"),
    }
}

/// `224r` §1.1: an old blob carrying ownership entries without designator bits (neither
/// `has_designator` nor `no_designator`) fails closed with `BlobWithoutDesignators` when
/// the policy has a name or label target (kills B1), while `@<hex>` and `::*` targets and
/// empty policies still succeed.
#[test]
fn fold_name_target_over_blob_without_designators_refused() {
    let k1 = d(1);
    let mut store = BTreeMap::new();
    let blob = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/old.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: k1,
                        kind: KeyKind::Function,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: false,
                        name: "legacy::old_fn(int)".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k1]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob])))] };
    let run = |pol: &str| {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(pol).unwrap();
        fold(&shards, &store, &NoFiles, &mut opts)
    };

    // Name or label target over old blob -> `BlobWithoutDesignators` naming `/src/old.h`.
    // WP-396: an `only` name target is guarded as `stay` is.
    for pol in [
        "stay legacy::old_fn\n",
        "stay legacy::old_fn(int)\n",
        "moves legacy::old_fn\n",
        "only legacy::old_fn\n",
    ] {
        let err = run(pol).unwrap_err();
        assert_eq!(
            err,
            FoldError::BlobWithoutDesignators { file: b"/src/old.h".to_vec() },
            "{pol}"
        );
        assert!(err.to_string().contains("/src/old.h"), "{err}");
    }

    // Empty policy, `@<hex>` target, and `::*` wildcard still succeed over old blobs.
    assert!(run("").is_ok());
    let out_key = run(&format!("stay @{k1}\n")).unwrap();
    assert_eq!(out_key.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    let out_wild = run("stay legacy::*\n").unwrap();
    assert_eq!(out_wild.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert_eq!(run(&format!("only @{k1}\n")).unwrap().stay_set.get(&k1), None);
    assert_eq!(run("only legacy::*\n").unwrap().stay_set.get(&k1), None);
}

/// Coordinator ruling 1 (`224r` §1.3): non-inline middle namespaces (`legacy::a::sub::Z`
/// next to `legacy::b::sub::Z`) are NEVER elided, so `stay sub::Z` fails with
/// `PolicyNamesNothing` (also kills D4).
#[test]
fn fold_non_inline_middle_namespace_not_elided() {
    let (k_a, k_b) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let blob = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/h.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        OwnershipEntry {
                            key: k_a,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", true), ("a", false), ("sub", false)],
                                "Z",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "a::sub::Z".to_owned(),
                            namespace_path: vec![
                                b"legacy".to_vec(),
                                b"a".to_vec(),
                                b"sub".to_vec(),
                            ],
                        },
                        OwnershipEntry {
                            key: k_b,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", true), ("b", false), ("sub", false)],
                                "Z",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "b::sub::Z".to_owned(),
                            namespace_path: vec![
                                b"legacy".to_vec(),
                                b"b".to_vec(),
                                b"sub".to_vec(),
                            ],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k_a, k_b]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob])))] };
    let run = |pol: &str| {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(pol).unwrap();
        fold(&shards, &store, &NoFiles, &mut opts)
    };

    // `a` and `b` are non-inline and cannot be elided -> `stay sub::Z` names nothing.
    let err = run("stay sub::Z\n").unwrap_err();
    assert!(matches!(err, FoldError::PolicyNamesNothing { .. }), "{err:?}");

    // `legacy` IS inline, so `stay a::sub::Z` binds ONLY `k_a` and `stay legacy::b::sub::Z` binds ONLY `k_b`.
    let out_a = run("stay a::sub::Z\n").unwrap();
    assert_eq!(out_a.stay_set.get(&k_a), Some(&[StayReason::S3Policy][..]));
    assert!(!out_a.stay_set.contains(&k_b));

    let out_b = run("stay legacy::b::sub::Z\n").unwrap();
    assert!(!out_b.stay_set.contains(&k_a));
    assert_eq!(out_b.stay_set.get(&k_b), Some(&[StayReason::S3Policy][..]));
}

/// Coordinator ruling 2: mixed inline root (`legacy`, inline) + non-inline (`sub`):
/// `label_for_entity` reads ONLY `Designator` fields (`all_scope_inline` is false when `sub`
/// is non-inline), never double-prefixes `sub::Z<...>`, and a label NEVER binds a unit
/// outside the target's scope (must answer `PolicyNamesNothing` if it would).
#[test]
fn fold_mixed_inline_root_non_inline_sub_label_never_binds_outside_scope() {
    let (k_inline_sub, k_other_sub) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let blob = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/h.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        // `inline namespace legacy { namespace sub { template <class T> struct Z<int T::*> {}; } }`
                        // Kiln prints `sub::Z<int type-parameter-0-0::*>`.
                        OwnershipEntry {
                            key: k_inline_sub,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", true), ("sub", false)],
                                "Z",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "sub::Z<int type-parameter-0-0::*>".to_owned(),
                            namespace_path: vec![b"legacy".to_vec(), b"sub".to_vec()],
                        },
                        // Non-inline sibling: `namespace legacy { namespace other { namespace sub { ... } } }`
                        OwnershipEntry {
                            key: k_other_sub,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", false), ("other", false), ("sub", false)],
                                "Z",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "legacy::other::sub::Z<int type-parameter-0-0::*>".to_owned(),
                            namespace_path: vec![
                                b"legacy".to_vec(),
                                b"other".to_vec(),
                                b"sub".to_vec(),
                            ],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k_inline_sub, k_other_sub]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob])))] };
    let run = |pol: &str| {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(pol).unwrap();
        fold(&shards, &store, &NoFiles, &mut opts)
    };

    // `sub::Z<...>` binds ONLY `k_inline_sub` (never `k_other_sub`).
    let out = run("stay sub::Z<int type-parameter-0-0::*>\n").unwrap();
    assert_eq!(out.stay_set.get(&k_inline_sub), Some(&[StayReason::S3Policy][..]));
    assert!(!out.stay_set.contains(&k_other_sub));

    // `legacy::sub::Z<...>` does NOT bind `k_other_sub` (and does not double-prefix); fails closed.
    let err = run("stay legacy::sub::Z<int type-parameter-0-0::*>\n").unwrap_err();
    assert!(matches!(err, FoldError::PolicyNamesNothing { .. }), "{err:?}");

    // Bare unqualified `Z<...>` never binds either unit.
    let err_bare = run("stay Z<int type-parameter-0-0::*>\n").unwrap_err();
    assert!(matches!(err_bare, FoldError::PolicyNamesNothing { .. }), "{err_bare:?}");
}

/// Interim label qualification for `no_designator` units (`using`-declarations, deduction guides)
/// inside an inline root namespace (observed from structured metadata only):
/// - `ever_unit == true` in `inline namespace legacy` qualifies `g` to `legacy::g`.
/// - `ever_unit == false` (a class member) in `inline namespace legacy` is NOT prefixed.
/// - `ever_unit == true` in `inline namespace legacy { namespace sub { ... } }` (non-inline `sub`)
///   is NOT double-prefixed.
#[test]
fn fold_no_designator_inline_root_unit_and_non_unit_labels() {
    let (k_cls, k_mem, k_using, k_sub_using) = (d(1), d(2), d(3), d(4));
    let mut store = BTreeMap::new();
    let blob = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/h.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        // `inline namespace legacy { struct S { operator int(); }; }`
                        OwnershipEntry {
                            key: k_cls,
                            kind: KeyKind::Class,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: Some(desig_ident(
                                &[("legacy", true)],
                                "S",
                                DesignatorHow::Declared,
                            )),
                            designator_known: true,
                            name: "S".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        // Class member: `no_designator`, `is_unit: false`, `unit: Some(k_cls)`.
                        OwnershipEntry {
                            key: k_mem,
                            kind: KeyKind::Function,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: false,
                            unit: Some(k_cls),
                            designator: None,
                            designator_known: true,
                            name: "S::operator int()".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        // `inline namespace legacy { using ::dep::g; }`: `no_designator`, `is_unit: true`.
                        OwnershipEntry {
                            key: k_using,
                            kind: KeyKind::UsingDeclaration,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "g".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        // `inline namespace legacy { namespace sub { using ::dep::h; } }`:
                        // `sub` is non-inline, so Kiln already prints `sub::h`.
                        OwnershipEntry {
                            key: k_sub_using,
                            kind: KeyKind::UsingDeclaration,
                            dependency: false,
                            rebuilt_opening: false,
                            is_unit: true,
                            unit: None,
                            designator: None,
                            designator_known: true,
                            name: "sub::h".to_owned(),
                            namespace_path: vec![b"legacy".to_vec(), b"sub".to_vec()],
                        },
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k_cls, k_using, k_sub_using]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob])))] };
    let run = |pol: &str| {
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(pol).unwrap();
        fold(&shards, &store, &NoFiles, &mut opts)
    };

    // `using ::dep::g;` under `inline namespace legacy` qualifies to `legacy::g`.
    let out = run("stay legacy::g\n").unwrap();
    assert_eq!(out.stay_set.get(&k_using), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.bindings[0].form, PolicyTargetForm::Label);

    // Non-unit member `S::operator int()` is NOT prefixed with `legacy::`.
    let out_mem = run("stay S::operator int()\n").unwrap();
    assert_eq!(out_mem.stay_set.get(&k_cls), Some(&[StayReason::S3Policy][..]));
    let err_mem = run("stay legacy::S::operator int()\n").unwrap_err();
    assert!(matches!(err_mem, FoldError::PolicyNamesNothing { .. }), "{err_mem:?}");

    // `sub::h` under non-inline `sub` inside inline `legacy` is NOT double-prefixed.
    let out_sub = run("stay sub::h\n").unwrap();
    assert_eq!(out_sub.stay_set.get(&k_sub_using), Some(&[StayReason::S3Policy][..]));
    let err_sub = run("stay legacy::sub::sub::h\n").unwrap_err();
    assert!(matches!(err_sub, FoldError::PolicyNamesNothing { .. }), "{err_sub:?}");
}

// ---------------------------------------------------------------------------
// WP-226: fold rule `S4Adl`, fact kind 7 `lookup_holds`, and `adl_hold` guard

/// Builds a canonical `LookupHoldsFact` row from unsorted rows/routes/bringers.
fn holds_row(mut rows: Vec<HoldRow>) -> FactRow {
    for r in &mut rows {
        for route in &mut r.routes {
            if let RouteKind::AdlNs { bringers } = &mut route.kind {
                bringers.sort();
                bringers.dedup();
            }
        }
        r.routes.sort();
        r.routes.dedup();
    }
    rows.sort_by(|a, b| (&a.routes, &a.holder).cmp(&(&b.routes, &b.holder)));
    LookupHoldsFact { rows }.into_row()
}

/// Builds a single-file blob with ownership entries (all owned units), single-member
/// openings (avoiding Mixed blocks), optional `PrimariesFact`, and `LookupHoldsFact`.
fn fold_holds(
    file: &[u8],
    entities: &[(Digest, &str)],
    primaries: Vec<PrimaryLink>,
    holds: Vec<HoldRow>,
    policy_text: &str,
) -> FoldOutput {
    let mut ent_vec: Vec<OwnershipEntry> =
        entities.iter().map(|&(k, name)| owned(k, KeyKind::Class, name, false)).collect();
    ent_vec.sort_by_key(|e| e.key);
    let keys: Vec<Digest> = ent_vec.iter().map(|e| e.key).collect();
    let mut rows =
        vec![OwnershipFact { entities: ent_vec, local: Vec::new() }.into_row(), members_row(&keys)];
    if !primaries.is_empty() {
        let mut links = primaries;
        links.sort();
        links.dedup();
        rows.push(PrimariesFact { links }.into_row());
    }
    if !holds.is_empty() {
        rows.push(holds_row(holds));
    }
    rows.sort_by_key(|r| r.kind);
    let mut store = BTreeMap::new();
    let b = put_blob(&mut store, &FactBlob::new(file.to_vec(), rows));
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse(policy_text).unwrap();
    fold(&shards, &store, &NoFiles, &mut opts).unwrap()
}

fn adl_route(found: UnitRef, bringers: Vec<UnitRef>) -> HoldRoute {
    HoldRoute { found, kind: RouteKind::AdlNs { bringers } }
}

fn ord_ns_route(found: UnitRef) -> HoldRoute {
    HoldRoute { found, kind: RouteKind::OrdNs }
}

fn ord_udir_route(found: UnitRef, directive: UnitRef) -> HoldRoute {
    HoldRoute { found, kind: RouteKind::OrdUdir { directives: vec![directive] } }
}

/// WP-226 / F1-ADL §7 `split_bringers`: disjunction, NOT iff.
/// `operator<<(OS &, X)`: `X` stays, `OS` moves, `op` moves -> `σ(op) = M ∈ {S, M}` ->
/// already alive -> 0 `S4Adl` stayers. Symmetric case (`op` stays, `X` stays, `OS` moves)
/// also leaves `OS` moving with 0 `S4Adl` stayers.
#[test]
fn adl_hold_split_bringers() {
    let (k_stream, k_item, k_op) = (d(1), d(2), d(3));
    let ents = [(k_stream, "legacy::OS"), (k_item, "legacy::X"), (k_op, "legacy::operator<<")];
    let row = HoldRow {
        class: HoldClass::HOp,
        site: 100,
        holder: None,
        routes: vec![adl_route(
            UnitRef::Keyed(k_op),
            vec![UnitRef::Keyed(k_stream), UnitRef::Keyed(k_item)],
        )],
    };

    // Case 1: X stays (S), OS moves (M), op moves (M) -> M ∈ {M, S} -> alive, no hold!
    let out1 = fold_holds(b"/src/os.h", &ents, vec![], vec![row.clone()], "stay legacy::X\n");
    assert_eq!(out1.stay_set.get(&k_item), Some(&[StayReason::S3Policy][..]));
    assert!(!out1.stay_set.contains(&k_stream), "OS must move");
    assert!(!out1.stay_set.contains(&k_op), "op must move");
    assert!(out1.notes.is_empty(), "no S4Adl report expected: {:?}", out1.notes);

    // Case 2: X stays (S), op stays (S), OS moves (M) -> S ∈ {M, S} -> alive, OS moves!
    let out2 = fold_holds(
        b"/src/os.h",
        &ents,
        vec![],
        vec![row],
        "stay legacy::X\nstay legacy::operator<<\n",
    );
    assert_eq!(out2.stay_set.get(&k_item), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out2.stay_set.get(&k_op), Some(&[StayReason::S3Policy][..]));
    assert!(!out2.stay_set.contains(&k_stream), "OS must move (disjunction, not iff)");
    assert!(out2.notes.is_empty(), "{:?}", out2.notes);
}

/// WP-226 / F1-ADL §7 `found_stays`: found stays, sole bringer moves -> sole bringer stays
/// with `StayReason::S4Adl` and one witnessing report line; reverse direction (`found` moves,
/// sole bringer stays) pulls `found` as `S4Adl`.
#[test]
fn adl_hold_found_stays() {
    let (k_b, k_op) = (d(1), d(2));
    let ents = [(k_b, "legacy::B"), (k_op, "legacy::operator|")];
    let row = HoldRow {
        class: HoldClass::HOp,
        site: 42,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(k_b)])],
    };

    // Found stays -> sole bringer stays as S4Adl.
    let out =
        fold_holds(b"/src/op.h", &ents, vec![], vec![row.clone()], "stay legacy::operator|\n");
    assert_eq!(out.stay_set.get(&k_op), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.stay_set.get(&k_b), Some(&[StayReason::S4Adl][..]));
    assert_eq!(
        out.notes,
        vec![format!("s4_adl: `legacy::B` ({k_b}) stays via h_op at /src/op.h@42")]
    );

    // Reverse: sole bringer stays -> found stays as S4Adl.
    let out_rev = fold_holds(b"/src/op.h", &ents, vec![], vec![row], "stay legacy::B\n");
    assert_eq!(out_rev.stay_set.get(&k_b), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out_rev.stay_set.get(&k_op), Some(&[StayReason::S4Adl][..]));
    assert_eq!(
        out_rev.notes,
        vec![format!("s4_adl: `legacy::operator|` ({k_op}) stays via h_op at /src/op.h@42")]
    );
}

/// WP-407: an `h_reach` row (a non-member function's potential reach from its parameter
/// types, WP-346) is forward-only. The function follows its bringer: when the bringer
/// stays, the function stays as `S4Adl` (arm `adl:h_reach`). A function that stays for
/// another reason holds no bringer: the bringer moves, the guard accepts the row, and
/// the fold reports the lost reach, one entry per function and bringer.
#[test]
fn wp407_h_reach_is_forward_only() {
    let (k_b, k_c, k_f) = (d(1), d(2), d(3));
    let ents = [(k_b, "legacy::B"), (k_c, "legacy::C"), (k_f, "legacy::f")];
    let reach = |found: UnitRef| HoldRow {
        class: HoldClass::HReach,
        site: 81,
        holder: None,
        routes: vec![adl_route(found, vec![UnitRef::Keyed(k_b), UnitRef::Keyed(k_c)])],
    };

    // The function stays: neither bringer is held, the reach from each is reported.
    let out = fold_holds(
        b"/src/f.h",
        &ents,
        vec![],
        vec![reach(UnitRef::Keyed(k_f))],
        "stay legacy::f\n",
    );
    assert_eq!(out.stay_set.get(&k_f), Some(&[StayReason::S3Policy][..]));
    assert!(!out.stay_set.contains(&k_b), "a staying function holds no bringer");
    assert!(!out.stay_set.contains(&k_c), "a staying function holds no bringer");
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    let lost: Vec<_> = out
        .adl_reach_lost
        .iter()
        .map(|r| (r.function, r.function_name.as_str(), r.from, r.from_name.as_str(), r.site))
        .collect();
    assert_eq!(
        lost,
        vec![
            (UnitRef::Keyed(k_f), "legacy::f", k_b, "legacy::B", 81),
            (UnitRef::Keyed(k_f), "legacy::f", k_c, "legacy::C", 81),
        ]
    );

    // Two rows lose the reach from `B`: one entry per function and type, at its least site.
    let mut first = reach(UnitRef::Keyed(k_f));
    first.site = 5;
    first.routes = vec![adl_route(UnitRef::Keyed(k_f), vec![UnitRef::Keyed(k_b)])];
    let out = fold_holds(
        b"/src/f.h",
        &ents,
        vec![],
        vec![first, reach(UnitRef::Keyed(k_f))],
        "stay legacy::f\n",
    );
    let lost: Vec<_> = out.adl_reach_lost.iter().map(|r| (r.from, r.site)).collect();
    assert_eq!(lost, vec![(k_b, 5), (k_c, 81)]);

    // A keyless (pinned) function holds nothing either.
    let out = fold_holds(b"/src/f.h", &ents, vec![], vec![reach(UnitRef::Pinned)], "");
    assert!(!out.stay_set.contains(&k_b) && !out.stay_set.contains(&k_c));
    assert_eq!(out.adl_reach_lost.len(), 2);
    assert!(out.adl_reach_lost.iter().all(|r| r.function == UnitRef::Pinned));

    // Forward: both bringers stay, so the function follows them.
    let out = fold_holds(
        b"/src/f.h",
        &ents,
        vec![],
        vec![reach(UnitRef::Keyed(k_f))],
        "stay legacy::B\nstay legacy::C\n",
    );
    assert_eq!(out.stay_set.get(&k_f), Some(&[StayReason::S4Adl][..]));
    assert!(out.adl_reach_lost.is_empty());
    assert_eq!(
        out.notes,
        vec![format!("s4_adl: `legacy::f` ({k_f}) stays via h_reach at /src/f.h@81")]
    );

    // One bringer stays and the function moves: alive, nothing added, nothing lost.
    let out = fold_holds(
        b"/src/f.h",
        &ents,
        vec![],
        vec![reach(UnitRef::Keyed(k_f))],
        "stay legacy::B\n",
    );
    assert!(!out.stay_set.contains(&k_f) && !out.stay_set.contains(&k_c));
    assert!(out.adl_reach_lost.is_empty());

    // Nothing stays: everything moves together.
    let out = fold_holds(b"/src/f.h", &ents, vec![], vec![reach(UnitRef::Keyed(k_f))], "");
    assert!(out.stay_set.entries.is_empty(), "{:?}", out.stay_set.entries);
    assert!(out.adl_reach_lost.is_empty());

    // The guard accepts a lost reach and still fails a violated row of any other class.
    let stays = |k: &Digest| *k == k_f;
    let rows = vec![(b"/src/f.h".to_vec(), reach(UnitRef::Keyed(k_f)))];
    assert!(check_holds(&rows, &stays).is_ok());
    let mut op = reach(UnitRef::Keyed(k_f));
    op.class = HoldClass::HOp;
    assert!(check_holds(&[(b"/src/f.h".to_vec(), op)], &stays).is_err());
    // A moving function whose bringers all stay is violated even for `h_reach`: the fold
    // repairs it by keeping the function.
    let stays_b = |k: &Digest| *k == k_b || *k == k_c;
    assert!(check_holds(&rows, &stays_b).is_err());
}

/// WP-407: an evidence row keeps its power to hold beside an `h_reach` row: the function
/// stays, the use's `h_named` row holds its bringer `B` as before, and the potential row
/// over `B` or `C` is then alive, so nothing is lost and `C` moves.
#[test]
fn wp407_evidence_row_still_holds_beside_h_reach() {
    let (k_b, k_c, k_f) = (d(1), d(2), d(3));
    let ents = [(k_b, "legacy::B"), (k_c, "legacy::C"), (k_f, "legacy::f")];
    let row = |class, bringers: Vec<UnitRef>| HoldRow {
        class,
        site: 9,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_f), bringers)],
    };
    let out = fold_holds(
        b"/src/f.h",
        &ents,
        vec![],
        vec![
            row(HoldClass::HNamed, vec![UnitRef::Keyed(k_b)]),
            row(HoldClass::HReach, vec![UnitRef::Keyed(k_b), UnitRef::Keyed(k_c)]),
        ],
        "stay legacy::f\n",
    );
    assert_eq!(out.stay_set.get(&k_b), Some(&[StayReason::S4Adl][..]));
    assert!(!out.stay_set.contains(&k_c));
    assert!(out.adl_reach_lost.is_empty(), "{:?}", out.adl_reach_lost);
    assert_eq!(
        out.notes,
        vec![format!("s4_adl: `legacy::B` ({k_b}) stays via h_named at /src/f.h@9")]
    );
}

/// WP-226 / F1-ADL §7 `two_enums`:
/// 1) Found stays with multiple moving bringers -> ONLY the least-key bringer holds (NOT all!).
/// 2) F1 `two_enums` two-step chain: `stay F` holds `using_op` (iter 1), then `G | G` holds
///    `G` as `S4Adl` (iter 2), leaving unrelated enum `H` moving.
#[test]
fn adl_hold_two_enums() {
    let (k_e1, k_e2, k_e3, k_op) = (d(1), d(2), d(3), d(4));
    let ents = [
        (k_e1, "legacy::E1"),
        (k_e2, "legacy::E2"),
        (k_e3, "legacy::E3"),
        (k_op, "legacy::using_op"),
    ];
    let row_multi = HoldRow {
        class: HoldClass::HOp,
        site: 77,
        holder: None,
        routes: vec![adl_route(
            UnitRef::Keyed(k_op),
            vec![UnitRef::Keyed(k_e1), UnitRef::Keyed(k_e2), UnitRef::Keyed(k_e3)],
        )],
    };
    let out =
        fold_holds(b"/src/enums.h", &ents, vec![], vec![row_multi], "stay legacy::using_op\n");
    assert_eq!(out.stay_set.get(&k_op), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.stay_set.get(&k_e1), Some(&[StayReason::S4Adl][..]));
    assert!(!out.stay_set.contains(&k_e2), "only least-key bringer may stay");
    assert!(!out.stay_set.contains(&k_e3), "only least-key bringer may stay");
    assert_eq!(
        out.notes,
        vec![format!("s4_adl: `legacy::E1` ({k_e1}) stays via h_op at /src/enums.h@77")]
    );

    // Two-step F1 shape: `stay E1` -> row(F|F) holds `using_op` -> row(G|G) holds `E2`,
    // while `E3` (not used with `using_op`) keeps moving.
    let out_chain = fold_holds(
        b"/src/enums.h",
        &ents,
        vec![],
        vec![
            HoldRow {
                class: HoldClass::HOp,
                site: 110,
                holder: None,
                routes: vec![adl_route(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(k_e1)])],
            },
            HoldRow {
                class: HoldClass::HOp,
                site: 140,
                holder: None,
                routes: vec![adl_route(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(k_e2)])],
            },
        ],
        "stay legacy::E1\n",
    );
    assert_eq!(out_chain.stay_set.get(&k_e1), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out_chain.stay_set.get(&k_op), Some(&[StayReason::S4Adl][..]));
    assert_eq!(out_chain.stay_set.get(&k_e2), Some(&[StayReason::S4Adl][..]));
    assert!(!out_chain.stay_set.contains(&k_e3), "unused sibling enum moves");
    assert_eq!(
        out_chain.notes,
        vec![
            format!("s4_adl: `legacy::E2` ({k_e2}) stays via h_op at /src/enums.h@140"),
            format!("s4_adl: `legacy::using_op` ({k_op}) stays via h_op at /src/enums.h@110"),
        ]
    );
}

/// WP-226 `ord_ns` in BOTH directions (`holder` stays -> `found` stays; `found` stays -> `holder`
/// stays), plus controls (both move / both stay -> 0 `S4Adl`).
#[test]
fn adl_hold_ord_ns_both_directions() {
    let (k_h, k_f) = (d(1), d(2));
    let ents = [(k_h, "legacy::user"), (k_f, "legacy::op")];
    let row = HoldRow {
        class: HoldClass::HOp,
        site: 55,
        holder: Some(UnitRef::Keyed(k_h)),
        routes: vec![ord_ns_route(UnitRef::Keyed(k_f))],
    };

    // Direction 1: holder stays -> found stays as S4Adl.
    let out1 = fold_holds(b"/src/ord.h", &ents, vec![], vec![row.clone()], "stay legacy::user\n");
    assert_eq!(out1.stay_set.get(&k_h), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out1.stay_set.get(&k_f), Some(&[StayReason::S4Adl][..]));
    assert_eq!(
        out1.notes,
        vec![format!("s4_adl: `legacy::op` ({k_f}) stays via h_op at /src/ord.h@55")]
    );

    // Direction 2: found stays -> holder stays as S4Adl.
    let out2 = fold_holds(b"/src/ord.h", &ents, vec![], vec![row.clone()], "stay legacy::op\n");
    assert_eq!(out2.stay_set.get(&k_f), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out2.stay_set.get(&k_h), Some(&[StayReason::S4Adl][..]));
    assert_eq!(
        out2.notes,
        vec![format!("s4_adl: `legacy::user` ({k_h}) stays via h_op at /src/ord.h@55")]
    );

    // Control: both move -> 0 stays.
    let out_m = fold_holds(b"/src/ord.h", &ents, vec![], vec![row.clone()], "");
    assert!(out_m.stay_set.entries.is_empty());
    assert!(out_m.notes.is_empty());

    // Control: both stay -> 0 S4Adl.
    let out_s =
        fold_holds(b"/src/ord.h", &ents, vec![], vec![row], "stay legacy::user\nstay legacy::op\n");
    assert_eq!(out_s.stay_set.get(&k_h), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out_s.stay_set.get(&k_f), Some(&[StayReason::S3Policy][..]));
    assert!(out_s.notes.is_empty());
}

/// WP-226 `ord_udir`: whenever the three `{found, D, holder}` are split, EVERY mover of the
/// three stays as `S4Adl`. Tests all 4 split shapes plus all-move and all-stay controls.
#[test]
fn adl_hold_ord_udir_all_movers_stay() {
    let (k_h, k_d, k_f) = (d(1), d(2), d(3));
    let ents = [(k_h, "legacy::user"), (k_d, "legacy::udir"), (k_f, "legacy::op")];
    let row = HoldRow {
        class: HoldClass::HOp,
        site: 88,
        holder: Some(UnitRef::Keyed(k_h)),
        routes: vec![ord_udir_route(UnitRef::Keyed(k_f), UnitRef::Keyed(k_d))],
    };

    // 1 stays, 2 move: each of the three as sole stayer pulls both movers.
    for (policy, s3, s4_a, s4_b) in [
        ("stay legacy::user\n", k_h, k_d, k_f),
        ("stay legacy::udir\n", k_d, k_h, k_f),
        ("stay legacy::op\n", k_f, k_h, k_d),
    ] {
        let out = fold_holds(b"/src/ud.h", &ents, vec![], vec![row.clone()], policy);
        assert_eq!(out.stay_set.get(&s3), Some(&[StayReason::S3Policy][..]), "{policy}");
        assert_eq!(out.stay_set.get(&s4_a), Some(&[StayReason::S4Adl][..]), "{policy}");
        assert_eq!(out.stay_set.get(&s4_b), Some(&[StayReason::S4Adl][..]), "{policy}");
        assert_eq!(out.notes.len(), 2, "{policy}: {:?}", out.notes);
    }

    // 2 stay, 1 moves (`found` and `holder` stay, `D` moves -> `D` stays as S4Adl).
    let out_d = fold_holds(
        b"/src/ud.h",
        &ents,
        vec![],
        vec![row.clone()],
        "stay legacy::user\nstay legacy::op\n",
    );
    assert_eq!(out_d.stay_set.get(&k_d), Some(&[StayReason::S4Adl][..]));
    assert_eq!(
        out_d.notes,
        vec![format!("s4_adl: `legacy::udir` ({k_d}) stays via h_op at /src/ud.h@88")]
    );

    // Controls: all 3 move / all 3 stay -> 0 S4Adl.
    let out_m = fold_holds(b"/src/ud.h", &ents, vec![], vec![row.clone()], "");
    assert!(out_m.stay_set.entries.is_empty());
    let out_s = fold_holds(
        b"/src/ud.h",
        &ents,
        vec![],
        vec![row],
        "stay legacy::user\nstay legacy::udir\nstay legacy::op\n",
    );
    assert!(out_s.notes.is_empty());
}

/// Two-link `ord_udir` fixture (review 245 MF-1): holder `user`, directives `udir1` then
/// `udir2` (one path of two links), found `op`.
fn ord_udir_two_link_row() -> ([(Digest, &'static str); 4], HoldRow) {
    let (k_h, k_d1, k_d2, k_f) = (d(1), d(2), d(3), d(4));
    let ents = [
        (k_h, "legacy::user"),
        (k_d1, "legacy::udir1"),
        (k_d2, "legacy::udir2"),
        (k_f, "legacy::op"),
    ];
    let row = HoldRow {
        class: HoldClass::HOp,
        site: 88,
        holder: Some(UnitRef::Keyed(k_h)),
        routes: vec![HoldRoute {
            found: UnitRef::Keyed(k_f),
            kind: RouteKind::OrdUdir {
                directives: vec![UnitRef::Keyed(k_d1), UnitRef::Keyed(k_d2)],
            },
        }],
    };
    (ents, row)
}

/// WP-245 review MF-1: the `ord_udir` liveness check holds EVERY link of a multi-directive
/// path (`all`, not `any`). `found`, the holder and D1 stay by policy; D2 moves, so the
/// route is dead and the repair keeps D2 as `S4Adl`. Kills mutant R2 (`all` -> `any`).
#[test]
fn ord_udir_two_directives_every_link_held() {
    let (ents, row) = ord_udir_two_link_row();
    let (k_d1, k_d2) = (d(2), d(3));
    let out = fold_holds(
        b"/src/ud2.h",
        &ents,
        vec![],
        vec![row],
        "stay legacy::user\nstay legacy::op\nstay legacy::udir1\n",
    );
    assert_eq!(out.stay_set.get(&k_d1), Some(&[StayReason::S3Policy][..]));
    assert_eq!(
        out.stay_set.get(&k_d2),
        Some(&[StayReason::S4Adl][..]),
        "{:?} {:?}",
        out.notes,
        out.stay_set
    );
    assert_eq!(out.notes.len(), 1, "{:?}", out.notes);
}

/// Mirror of `ord_udir_two_directives_every_link_held`: D2 stays by policy, D1 (the first
/// link) moves and is kept as `S4Adl`.
#[test]
fn ord_udir_two_directives_every_link_held_mirror() {
    let (ents, row) = ord_udir_two_link_row();
    let (k_d1, k_d2) = (d(2), d(3));
    let out = fold_holds(
        b"/src/ud2.h",
        &ents,
        vec![],
        vec![row],
        "stay legacy::user\nstay legacy::op\nstay legacy::udir2\n",
    );
    assert_eq!(out.stay_set.get(&k_d2), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.stay_set.get(&k_d1), Some(&[StayReason::S4Adl][..]), "{:?}", out.notes);
    assert_eq!(out.notes.len(), 1, "{:?}", out.notes);
}

/// WP-226 / F1-ADL §7 `fold_guard`: a violated `lookup_holds` row after the stay-set fixed
/// point fails the fold closed with `FoldError::AdlHold` (`fold: adl_hold: ...`), both
/// end-to-end through `fold()` (when `S4Adl` is removed from `opts.rules`) and directly via
/// `check_holds`.
#[test]
fn adl_hold_fold_guard() {
    let (k_b, k_op) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let blob_id = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/guard.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        owned(k_b, KeyKind::Class, "legacy::B", false),
                        owned(k_op, KeyKind::Function, "legacy::op", false),
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k_b, k_op]),
                holds_row(vec![HoldRow {
                    class: HoldClass::HOp,
                    site: 321,
                    holder: None,
                    routes: vec![adl_route(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(k_b)])],
                }]),
            ],
        ),
    );
    let shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob_id])))] };

    // End-to-end through `fold()` with `S4Adl` stripped from `opts.rules`: the guard fires!
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse("stay legacy::op\n").unwrap();
    opts.rules.clear();
    let err = fold(&shards, &store, &NoFiles, &mut opts).unwrap_err();
    assert_eq!(
        err,
        FoldError::AdlHold { file: b"/src/guard.h".to_vec(), site: 321, class: HoldClass::HOp }
    );
    assert!(err.to_string().starts_with("fold: adl_hold: "), "{err}");
    assert!(err.to_string().contains("/src/guard.h@321"), "{err}");

    // Direct `check_holds` guard checks across all route kinds and defensive degenerate rows.
    let r_adl = HoldRow {
        class: HoldClass::HNamed,
        site: 10,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(k_b)])],
    };
    assert!(check_holds(&[(b"/a.h".to_vec(), r_adl.clone())], &|k| *k == k_op).is_err());
    assert!(check_holds(&[(b"/a.h".to_vec(), r_adl.clone())], &|k| *k == k_b).is_err());
    assert!(
        check_holds(&[(b"/a.h".to_vec(), r_adl.clone())], &|k| *k == k_op || *k == k_b).is_ok()
    );
    assert!(check_holds(&[(b"/a.h".to_vec(), r_adl)], &|_| false).is_ok());

    let r_ord = HoldRow {
        class: HoldClass::HRo,
        site: 20,
        holder: Some(UnitRef::Keyed(k_b)),
        routes: vec![ord_ns_route(UnitRef::Keyed(k_op))],
    };
    assert!(check_holds(&[(b"/a.h".to_vec(), r_ord.clone())], &|k| *k == k_op).is_err());
    assert!(check_holds(&[(b"/a.h".to_vec(), r_ord)], &|k| *k == k_op || *k == k_b).is_ok());

    // Defensive: empty routes, empty bringers, or missing holder on ord_ns fail closed.
    let r_empty = HoldRow { class: HoldClass::HImp, site: 30, holder: None, routes: vec![] };
    assert!(check_holds(&[(b"/a.h".to_vec(), r_empty)], &|_| true).is_err());
    let r_empty_b = HoldRow {
        class: HoldClass::HImp,
        site: 31,
        holder: None,
        routes: vec![adl_route(UnitRef::Pinned, vec![])],
    };
    assert!(check_holds(&[(b"/a.h".to_vec(), r_empty_b)], &|_| true).is_err());
    let r_no_h = HoldRow {
        class: HoldClass::HImp,
        site: 32,
        holder: None,
        routes: vec![ord_ns_route(UnitRef::Pinned)],
    };
    assert!(check_holds(&[(b"/a.h".to_vec(), r_no_h)], &|_| true).is_err());
}

/// WP-226 mixed rows (ADL + ordinary):
/// 1) One live route is enough -> no spurious `S4Adl` stay.
/// 2) When BOTH routes are violated with the same repair size (1 unit), **ADL-first**
///    tie-breaking wins even when the ordinary repair has a strictly smaller key!
/// 3) **Fewest units** beats both route order and least key (1-unit beats 2-unit).
/// 4) Two `AdlNs` routes of equal size (1 unit) break ties by least key.
#[test]
fn adl_hold_mixed_routes_disjunction_and_tie_breaking() {
    let (k_holder, k_found, k_bringer, k_udir, k_alt_found, k_alt_bringer) =
        (d(1), d(2), d(3), d(4), d(5), d(6));
    let ents = [
        (k_holder, "legacy::holder"),
        (k_found, "legacy::found"),
        (k_bringer, "legacy::bringer"),
        (k_udir, "legacy::udir"),
        (k_alt_found, "legacy::found2"),
        (k_alt_bringer, "legacy::bringer2"),
    ];

    // Part 1a: AdlNs violated (`found` M, `bringer` S) + OrdNs alive (`found` M, `holder` M) ->
    // one live route suffices -> 0 S4Adl stays!
    let mixed = HoldRow {
        class: HoldClass::HOp,
        site: 200,
        holder: Some(UnitRef::Keyed(k_holder)),
        routes: vec![
            adl_route(UnitRef::Keyed(k_found), vec![UnitRef::Keyed(k_bringer)]),
            ord_ns_route(UnitRef::Keyed(k_found)),
        ],
    };
    let live_ord =
        fold_holds(b"/src/mix.h", &ents, vec![], vec![mixed.clone()], "stay legacy::bringer\n");
    assert!(!live_ord.stay_set.contains(&k_found), "live ord_ns route suffices");
    assert!(!live_ord.stay_set.contains(&k_holder));
    assert!(live_ord.notes.is_empty());

    // Part 1b: OrdNs violated (`found` M, `holder` S) + AdlNs alive (`found` M, `bringer` M) ->
    // one live route suffices -> 0 S4Adl stays!
    let live_adl =
        fold_holds(b"/src/mix.h", &ents, vec![], vec![mixed.clone()], "stay legacy::holder\n");
    assert!(!live_adl.stay_set.contains(&k_found), "live adl_ns route suffices");
    assert!(!live_adl.stay_set.contains(&k_bringer));
    assert!(live_adl.notes.is_empty());

    // Part 2 (pins ADL-first tie-breaking!): `found` stays (S), `holder` (d(1)) moves (M),
    // `bringer` (d(3)) moves (M). Both routes are violated and each needs 1 unit:
    //   AdlNs repair = {k_bringer = d(3)} (1 unit, ADL)
    //   OrdNs repair = {k_holder = d(1)} (1 unit, Ord; smaller key!)
    // ADL-first MUST pick k_bringer = d(3) and leave k_holder = d(1) moving!
    let adl_wins = fold_holds(b"/src/mix.h", &ents, vec![], vec![mixed], "stay legacy::found\n");
    assert_eq!(adl_wins.stay_set.get(&k_found), Some(&[StayReason::S3Policy][..]));
    assert_eq!(
        adl_wins.stay_set.get(&k_bringer),
        Some(&[StayReason::S4Adl][..]),
        "ADL-first tie-break must pick bringer over holder"
    );
    assert!(
        !adl_wins.stay_set.contains(&k_holder),
        "holder must move when ADL-first picks bringer"
    );

    // Part 3a (fewest units beats key): OrdUdir route 1 needs 2 units `{d(1), d(4)}`,
    // OrdUdir route 2 needs 1 unit `{d(6)}`.
    let fewest_row = HoldRow {
        class: HoldClass::HDep,
        site: 210,
        holder: Some(UnitRef::Keyed(k_found)),
        routes: vec![
            ord_udir_route(UnitRef::Keyed(k_holder), UnitRef::Keyed(k_udir)),
            ord_udir_route(UnitRef::Keyed(k_alt_bringer), UnitRef::Keyed(k_found)),
        ],
    };
    let fewest = fold_holds(b"/src/mix.h", &ents, vec![], vec![fewest_row], "stay legacy::found\n");
    assert_eq!(fewest.stay_set.get(&k_alt_bringer), Some(&[StayReason::S4Adl][..]));
    assert!(!fewest.stay_set.contains(&k_holder), "2-unit repair must lose to 1-unit repair");
    assert!(!fewest.stay_set.contains(&k_udir), "2-unit repair must lose to 1-unit repair");

    // Part 3b (fewest units with deduplicated ord_udir): route 1 needs 2 distinct movers
    // `{d(1), d(4)}`, route 2 has `found == directive == k_alt_bringer` (1 distinct mover `{d(6)}`)
    // -> deduplicated 1-unit repair wins!
    let dedup_udir = HoldRow {
        class: HoldClass::HDep,
        site: 215,
        holder: Some(UnitRef::Keyed(k_found)),
        routes: vec![
            ord_udir_route(UnitRef::Keyed(k_holder), UnitRef::Keyed(k_udir)),
            ord_udir_route(UnitRef::Keyed(k_alt_bringer), UnitRef::Keyed(k_alt_bringer)),
        ],
    };
    let deduped =
        fold_holds(b"/src/mix.h", &ents, vec![], vec![dedup_udir], "stay legacy::found\n");
    assert_eq!(deduped.stay_set.get(&k_alt_bringer), Some(&[StayReason::S4Adl][..]));
    assert!(!deduped.stay_set.contains(&k_holder));
    assert!(!deduped.stay_set.contains(&k_udir));

    // Part 3c (two AdlNs routes of equal size 1 break ties by least key):
    // `k_found` stays, `k_alt_found` stays; route A has bringer `d(6)`, route B has bringer `d(3)`.
    let two_adl = HoldRow {
        class: HoldClass::HOp,
        site: 220,
        holder: None,
        routes: vec![
            adl_route(UnitRef::Keyed(k_found), vec![UnitRef::Keyed(k_alt_bringer)]),
            adl_route(UnitRef::Keyed(k_alt_found), vec![UnitRef::Keyed(k_bringer)]),
        ],
    };
    let least_key = fold_holds(
        b"/src/mix.h",
        &ents,
        vec![],
        vec![two_adl],
        "stay legacy::found\nstay legacy::found2\n",
    );
    assert_eq!(least_key.stay_set.get(&k_bringer), Some(&[StayReason::S4Adl][..]));
    assert!(
        !least_key.stay_set.contains(&k_alt_bringer),
        "least key wins across equal-rank ADL routes"
    );
}

/// WP-226 `pinned` (keyless: always stays) and `fixed` (outside the root: never moves) units
/// across `adl_ns`, `ord_ns`, and `ord_udir`.
#[test]
fn adl_hold_pinned_and_fixed_units() {
    let (k_b1, k_b2, k_found, k_holder) = (d(1), d(2), d(3), d(4));
    let ents = [
        (k_b1, "legacy::B1"),
        (k_b2, "legacy::B2"),
        (k_found, "legacy::F"),
        (k_holder, "legacy::H"),
    ];

    // 1) `found: Pinned` (always S) with two moving bringers [B1, B2] -> least-key B1 stays as
    // S4Adl, B2 moves!
    let r_pin = HoldRow {
        class: HoldClass::HEnt,
        site: 10,
        holder: None,
        routes: vec![adl_route(UnitRef::Pinned, vec![UnitRef::Keyed(k_b1), UnitRef::Keyed(k_b2)])],
    };
    let pin_least = fold_holds(b"/src/pf.h", &ents, vec![], vec![r_pin.clone()], "");
    assert_eq!(pin_least.stay_set.get(&k_b1), Some(&[StayReason::S4Adl][..]));
    assert!(!pin_least.stay_set.contains(&k_b2), "only least-key bringer holds for pinned found");

    // 2) `found: Pinned` with B2 already staying -> S ∈ {M, S} -> already alive, B1 moves!
    let pin_split = fold_holds(b"/src/pf.h", &ents, vec![], vec![r_pin], "stay legacy::B2\n");
    assert_eq!(pin_split.stay_set.get(&k_b2), Some(&[StayReason::S3Policy][..]));
    assert!(!pin_split.stay_set.contains(&k_b1));
    assert!(pin_split.notes.is_empty());

    // 3) `bringers: [Pinned]` with moving `found` -> `found` stays as S4Adl.
    let r_pin_b = HoldRow {
        class: HoldClass::HEnt,
        site: 20,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_found), vec![UnitRef::Pinned])],
    };
    let pin_bringer = fold_holds(b"/src/pf.h", &ents, vec![], vec![r_pin_b], "");
    assert_eq!(pin_bringer.stay_set.get(&k_found), Some(&[StayReason::S4Adl][..]));

    // 4) `Fixed` outside the root (`using namespace legacy;` in `::`, called from `main()`):
    // `ord_udir { found: F (M), directive: Fixed (S), holder: Fixed (S) }` -> F stays as S4Adl!
    let r_fix_udir = HoldRow {
        class: HoldClass::HOp,
        site: 30,
        holder: Some(UnitRef::Fixed),
        routes: vec![ord_udir_route(UnitRef::Keyed(k_found), UnitRef::Fixed)],
    };
    let fix_udir_both = fold_holds(b"/src/pf.h", &ents, vec![], vec![r_fix_udir], "");
    assert_eq!(fix_udir_both.stay_set.get(&k_found), Some(&[StayReason::S4Adl][..]));

    // 5) `ord_udir { found: F (M), directive: Fixed (S), holder: H (M) }` -> BOTH F and H stay!
    let r_fix_d = HoldRow {
        class: HoldClass::HOp,
        site: 40,
        holder: Some(UnitRef::Keyed(k_holder)),
        routes: vec![ord_udir_route(UnitRef::Keyed(k_found), UnitRef::Fixed)],
    };
    let fix_udir_dir = fold_holds(b"/src/pf.h", &ents, vec![], vec![r_fix_d], "");
    assert_eq!(fix_udir_dir.stay_set.get(&k_found), Some(&[StayReason::S4Adl][..]));
    assert_eq!(fix_udir_dir.stay_set.get(&k_holder), Some(&[StayReason::S4Adl][..]));

    // 6) `ord_ns { found: F (M), holder: Fixed (S) }` -> F stays as S4Adl.
    let r_fix_ord = HoldRow {
        class: HoldClass::HRo,
        site: 50,
        holder: Some(UnitRef::Fixed),
        routes: vec![ord_ns_route(UnitRef::Keyed(k_found))],
    };
    let fix_ord_holder = fold_holds(b"/src/pf.h", &ents, vec![], vec![r_fix_ord], "");
    assert_eq!(fix_ord_holder.stay_set.get(&k_found), Some(&[StayReason::S4Adl][..]));

    // 7) `adl_ns { found: F, bringers: [B1 (M), Fixed (S)] }`:
    // - F moves -> M ∈ {M, S} -> alive, 0 stays.
    // - F stays -> S ∈ {M, S} -> alive, B1 moves (Fixed brings it on S!).
    let r_fix_adl = HoldRow {
        class: HoldClass::HNamed,
        site: 60,
        holder: None,
        routes: vec![adl_route(
            UnitRef::Keyed(k_found),
            vec![UnitRef::Keyed(k_b1), UnitRef::Fixed],
        )],
    };
    let fix_adl_move = fold_holds(b"/src/pf.h", &ents, vec![], vec![r_fix_adl.clone()], "");
    assert!(fix_adl_move.stay_set.entries.is_empty());
    let fix_adl_stay = fold_holds(b"/src/pf.h", &ents, vec![], vec![r_fix_adl], "stay legacy::F\n");
    assert_eq!(fix_adl_stay.stay_set.get(&k_found), Some(&[StayReason::S3Policy][..]));
    assert!(!fix_adl_stay.stay_set.contains(&k_b1), "Fixed bringer already satisfies S side");
    assert!(fix_adl_stay.notes.is_empty());

    // 8) `adl_ns { found: Fixed (S), bringers: [B1 (M), B2 (M)] }` -> least-key B1 stays as S4Adl.
    let r_fix_found = HoldRow {
        class: HoldClass::HImp,
        site: 70,
        holder: None,
        routes: vec![adl_route(UnitRef::Fixed, vec![UnitRef::Keyed(k_b1), UnitRef::Keyed(k_b2)])],
    };
    let fix_found_stays = fold_holds(b"/src/pf.h", &ents, vec![], vec![r_fix_found], "");
    assert_eq!(fix_found_stays.stay_set.get(&k_b1), Some(&[StayReason::S4Adl][..]));
    assert!(
        !fix_found_stays.stay_set.contains(&k_b2),
        "only least-key bringer holds for Fixed found"
    );
}

/// Adversarial variants:
/// 1) Multi-iteration `S4Adl` <-> `S7` fixed-point chaining.
/// 2) Observer-order independence and deterministic witnessing site across multiple blobs.
/// 3) `FoldOptions` reuse across two distinct `fold()` calls (`FoldRule::reset`).
/// 4) `verify_basis` freshness with kind 7 `lookup_holds`.
/// 5) `HoldClass::HNamed` enforced by default (fail-closed) and TU-local `S4Adl` reporting.
#[allow(
    clippy::too_many_lines,
    reason = "covers S4Adl+S7 chaining, determinism, reset, verify_basis, TU-local"
)]
#[test]
fn adl_hold_chaining_determinism_reset_and_local() {
    // Variant 1: S3(k1) -> S4Adl(k2) -> S7(k3) -> S4Adl(k4) -> S7(k5).
    let (k1, k2, k3, k4, k5) = (d(1), d(2), d(3), d(4), d(5));
    let ents = [
        (k1, "legacy::K1"),
        (k2, "legacy::K2"),
        (k3, "legacy::K3"),
        (k4, "legacy::K4"),
        (k5, "legacy::K5"),
    ];
    let out = fold_holds(
        b"/src/chain.h",
        &ents,
        vec![
            PrimaryLink { dependent: k3, primary: k2 },
            PrimaryLink { dependent: k5, primary: k4 },
        ],
        vec![
            HoldRow {
                class: HoldClass::HNamed,
                site: 100,
                holder: None,
                routes: vec![adl_route(UnitRef::Keyed(k1), vec![UnitRef::Keyed(k2)])],
            },
            HoldRow {
                class: HoldClass::HImp,
                site: 200,
                holder: Some(UnitRef::Keyed(k4)),
                routes: vec![ord_ns_route(UnitRef::Keyed(k3))],
            },
        ],
        "stay legacy::K1\n",
    );
    assert_eq!(out.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.stay_set.get(&k2), Some(&[StayReason::S4Adl][..]));
    assert_eq!(out.stay_set.get(&k3), Some(&[StayReason::S7Primary][..]));
    assert_eq!(out.stay_set.get(&k4), Some(&[StayReason::S4Adl][..]));
    assert_eq!(out.stay_set.get(&k5), Some(&[StayReason::S7Primary][..]));
    assert_eq!(
        out.notes,
        vec![
            format!("s4_adl: `legacy::K2` ({k2}) stays via h_named at /src/chain.h@100"),
            format!("s4_adl: `legacy::K4` ({k4}) stays via h_imp at /src/chain.h@200"),
        ]
    );

    // Variant 2 + 4: two observers in opposite order with two blobs witnessing the same
    // S4Adl stayer at `/src/a.h@10` and `/src/z.h@99` -> identical basis and deterministic
    // canonical witness `/src/a.h@10`, and `verify_basis` returns `Fresh`.
    let mut store = BTreeMap::new();
    let b_z = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/z.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        owned(k1, KeyKind::Function, "legacy::op", false),
                        owned(k2, KeyKind::Class, "legacy::B", false),
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k1, k2]),
                holds_row(vec![HoldRow {
                    class: HoldClass::HOp,
                    site: 99,
                    holder: None,
                    routes: vec![adl_route(UnitRef::Keyed(k1), vec![UnitRef::Keyed(k2)])],
                }]),
            ],
        ),
    );
    let b_a = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![holds_row(vec![HoldRow {
                class: HoldClass::HOp,
                site: 10,
                holder: None,
                routes: vec![adl_route(UnitRef::Keyed(k1), vec![UnitRef::Keyed(k2)])],
            }])],
        ),
    );
    let s1 = VecShards {
        items: vec![
            (d(0x11), Some(make_shard(d(0x11), true, vec![b_z]))),
            (d(0x12), Some(make_shard(d(0x12), true, vec![b_a]))),
        ],
    };
    let s2 = VecShards {
        items: vec![
            (d(0x12), Some(make_shard(d(0x12), true, vec![b_a]))),
            (d(0x11), Some(make_shard(d(0x11), true, vec![b_z]))),
        ],
    };
    let mut o1 = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    o1.policy = Policy::parse("stay legacy::op\n").unwrap();
    let r1 = fold(&s1, &store, &NoFiles, &mut o1).unwrap();
    let mut o2 = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    o2.policy = Policy::parse("stay legacy::op\n").unwrap();
    let r2 = fold(&s2, &store, &NoFiles, &mut o2).unwrap();
    assert_eq!(r1.root_digest, r2.root_digest);
    assert_eq!(r1.stay_set, r2.stay_set);
    assert_eq!(r1.notes, r2.notes);
    assert_eq!(r1.notes, vec![format!("s4_adl: `legacy::B` ({k2}) stays via h_op at /src/a.h@10")]);

    // Verify basis freshness with kind 7 present.
    let s_verify = VecShards {
        items: vec![
            (d(0x11), Some(make_shard_consulted(d(0x11), true, vec![b_z], r1.root_digest, vec![]))),
            (d(0x12), Some(make_shard_consulted(d(0x12), true, vec![b_a], r1.root_digest, vec![]))),
        ],
    };
    let mut o_ver = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    o_ver.policy = Policy::parse("stay legacy::op\n").unwrap();
    assert!(matches!(
        verify_basis(&r1.basis, &r1.parts_bytes, &s_verify, &store, &NoFiles, &mut o_ver).unwrap(),
        BasisCheckOutcome::Fresh(_)
    ));

    // Variant 3: reusing `FoldOptions` (`o1`) on a second shard set with NO holds resets S4Adl.
    let mut store_empty = BTreeMap::new();
    let b_plain = put_blob(
        &mut store_empty,
        &FactBlob::new(
            b"/src/plain.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        owned(k1, KeyKind::Function, "legacy::op", false),
                        owned(k2, KeyKind::Class, "legacy::B", false),
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k1, k2]),
            ],
        ),
    );
    let s_plain =
        VecShards { items: vec![(d(0x20), Some(make_shard(d(0x20), true, vec![b_plain])))] };
    let r_reused = fold(&s_plain, &store_empty, &NoFiles, &mut o1).unwrap();
    assert!(!r_reused.stay_set.contains(&k2), "reused FoldOptions must not leak prior holds");
    assert!(r_reused.notes.is_empty(), "{:?}", r_reused.notes);

    // Variant 5: TU-local unit kept by S4Adl appears in `local_kept` and displays its name.
    let raw_local = d(0x44);
    let scoped_local = local_unit_key(&raw_local, b"/src/tu.cpp");
    let mut store_loc = BTreeMap::new();
    let b_loc = put_blob(
        &mut store_loc,
        &FactBlob::new(
            b"/src/tu.cpp".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![owned(k1, KeyKind::Function, "legacy::op", false)],
                    local: vec![owned(raw_local, KeyKind::Class, "legacy::(anon)::LocalT", false)],
                }
                .into_row(),
                members_row(&[k1, scoped_local]),
                holds_row(vec![HoldRow {
                    class: HoldClass::HOp,
                    site: 77,
                    holder: None,
                    routes: vec![adl_route(UnitRef::Keyed(k1), vec![UnitRef::Keyed(scoped_local)])],
                }]),
            ],
        ),
    );
    let s_loc = VecShards { items: vec![(d(0x30), Some(make_shard(d(0x30), true, vec![b_loc])))] };
    let mut o_loc = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    o_loc.policy = Policy::parse("stay legacy::op\n").unwrap();
    let r_loc = fold(&s_loc, &store_loc, &NoFiles, &mut o_loc).unwrap();
    assert_eq!(r_loc.stay_set.get(&scoped_local), Some(&[StayReason::S4Adl][..]));
    assert_eq!(
        r_loc.stay_set.local_kept,
        vec![LocalResident { key: raw_local, file: b"/src/tu.cpp".to_vec() }]
    );
    assert_eq!(
        r_loc.notes,
        vec![format!(
            "s4_adl: `legacy::(anon)::LocalT` ({scoped_local}) stays via h_op at /src/tu.cpp@77"
        )]
    );

    // Direct `S4Adl::new()` sanity check (trait interface).
    let s4 = S4Adl::new();
    assert_eq!(s4.name(), "s4-adl");
    assert_eq!(s4.fact_kinds(), &[slip_model::migrate::FACT_KIND_LOOKUP_HOLDS]);
    assert!(s4.witnesses().is_empty());

    // Variant 6: `S4Adl` stayer inside a shared namespace opening turns the block `Mixed`
    // and emits a `StayerRun` wrapping only the S4Adl stayer.
    let mut store_mix = BTreeMap::new();
    let b_mix = put_blob(
        &mut store_mix,
        &FactBlob::new(
            b"/src/x.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        owned(k1, KeyKind::Class, "legacy::Keep", false),
                        owned(k2, KeyKind::Class, "legacy::Move", false),
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                MembersFact {
                    openings: vec![opening_at(
                        &["legacy"],
                        0,
                        18,
                        60,
                        &[(20, 30, k1), (40, 50, k2)],
                        false,
                    )],
                    outside: Vec::new(),
                }
                .into_row(),
                holds_row(vec![HoldRow {
                    class: HoldClass::HEnt,
                    site: 25,
                    holder: None,
                    routes: vec![adl_route(UnitRef::Pinned, vec![UnitRef::Keyed(k1)])],
                }]),
            ],
        ),
    );
    let s_mix = VecShards { items: vec![(d(0x31), Some(make_shard(d(0x31), true, vec![b_mix])))] };
    let r_mix = fold(
        &s_mix,
        &store_mix,
        &blank_x(65),
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let blk = &r_mix.file_parts[b"/src/x.h".as_slice()].blocks[0];
    assert_eq!(blk.disposition, BlockDisposition::Mixed);
    assert_eq!(blk.runs.len(), 1);
    assert_eq!(blk.runs[0].keys, vec![k1]);
}

/// WP-226 FR1 F1: every `UnitRef::Keyed` in kind 7 `lookup_holds` must name a known fold unit
/// before the fixed-point loop begins; unknown keys and SF-I2 non-unit members fail closed with
/// `FoldError::UnitUnknown` even when the row would otherwise read as alive.
#[allow(
    clippy::too_many_lines,
    reason = "covers both reviewer F1 repros plus all UnitRef positions, deps, and TU-local keys"
)]
#[test]
fn adl_hold_unknown_unit_fails_closed() {
    let run_custom = |units: &[(Digest, &str)],
                      extra_entities: Vec<OwnershipEntry>,
                      local_entities: Vec<OwnershipEntry>,
                      member_keys: &[Digest],
                      holds: Vec<HoldRow>,
                      policy_text: &str|
     -> Result<FoldOutput, FoldError> {
        let mut ents: Vec<OwnershipEntry> =
            units.iter().map(|&(k, name)| owned(k, KeyKind::Class, name, false)).collect();
        ents.extend(extra_entities);
        ents.sort_by_key(|e| e.key);
        let mut local_sorted = local_entities;
        local_sorted.sort_by_key(|e| e.key);
        let mut mkeys = member_keys.to_vec();
        mkeys.sort();
        mkeys.dedup();
        let mut rows = vec![
            OwnershipFact { entities: ents, local: local_sorted }.into_row(),
            members_row(&mkeys),
            holds_row(holds),
        ];
        rows.sort_by_key(|r| r.kind);
        let mut store = BTreeMap::new();
        let b = put_blob(&mut store, &FactBlob::new(b"/src/f1.h".to_vec(), rows));
        let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(policy_text).unwrap();
        fold(&shards, &store, &NoFiles, &mut opts)
    };

    let (k_op, k_u, k_b, k_m, k_ghost) = (d(1), d(2), d(3), d(4), d(9));

    // Repro 1 (`zz_r226_unknown_unit_alive_is_silent`): unknown bringer on an "alive" row
    // (both moving) MUST fail closed with UnitUnknown, never silently fold Ok!
    let r_alive = HoldRow {
        class: HoldClass::HOp,
        site: 5,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(k_ghost)])],
    };
    let err1 = run_custom(&[(k_op, "legacy::op")], vec![], vec![], &[k_op], vec![r_alive], "")
        .unwrap_err();
    assert_eq!(err1, FoldError::UnitUnknown { key: k_ghost, name: None });

    // Repro 2 (`zz_r226_non_unit_key_rule_and_guard_disagree`): SF-I2 non-unit member
    // (`is_unit: false, unit: Some(k_u)`) MUST fail closed with UnitUnknown (never AdlHold and
    // never silently mapped to k_u).
    let member_ent = OwnershipEntry {
        key: k_m,
        kind: KeyKind::Function,
        dependency: false,
        rebuilt_opening: false,
        is_unit: false,
        unit: Some(k_u),
        designator: None,
        designator_known: true,
        name: "legacy::U::m".to_owned(),
        namespace_path: vec![b"legacy".to_vec()],
    };
    let r_non_unit = HoldRow {
        class: HoldClass::HOp,
        site: 7,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_m), vec![UnitRef::Keyed(k_b)])],
    };
    let err2 = run_custom(
        &[(k_u, "legacy::U"), (k_b, "legacy::B")],
        vec![member_ent],
        vec![],
        &[k_u, k_b],
        vec![r_non_unit],
        "stay legacy::U\n",
    )
    .unwrap_err();
    assert_eq!(err2, FoldError::UnitUnknown { key: k_m, name: Some("legacy::U::m".to_owned()) });

    // Variant F1-a: unknown Keyed in `holder` on an otherwise-live `ord_ns` row.
    let r_bad_holder = HoldRow {
        class: HoldClass::HOp,
        site: 10,
        holder: Some(UnitRef::Keyed(k_ghost)),
        routes: vec![ord_ns_route(UnitRef::Keyed(k_op))],
    };
    let err_h =
        run_custom(&[(k_op, "legacy::op")], vec![], vec![], &[k_op], vec![r_bad_holder], "")
            .unwrap_err();
    assert_eq!(err_h, FoldError::UnitUnknown { key: k_ghost, name: None });

    // Variant F1-b: unknown Keyed in `found` on an otherwise-live `adl_ns` row.
    let r_bad_found = HoldRow {
        class: HoldClass::HOp,
        site: 11,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_ghost), vec![UnitRef::Keyed(k_b)])],
    };
    let err_f = run_custom(&[(k_b, "legacy::B")], vec![], vec![], &[k_b], vec![r_bad_found], "")
        .unwrap_err();
    assert_eq!(err_f, FoldError::UnitUnknown { key: k_ghost, name: None });

    // Variant F1-c: unknown Keyed in `ord_udir.directive` on an otherwise-live row.
    let r_bad_dir = HoldRow {
        class: HoldClass::HOp,
        site: 12,
        holder: Some(UnitRef::Keyed(k_u)),
        routes: vec![ord_udir_route(UnitRef::Keyed(k_op), UnitRef::Keyed(k_ghost))],
    };
    let err_d = run_custom(
        &[(k_op, "legacy::op"), (k_u, "legacy::U")],
        vec![],
        vec![],
        &[k_op, k_u],
        vec![r_bad_dir],
        "",
    )
    .unwrap_err();
    assert_eq!(err_d, FoldError::UnitUnknown { key: k_ghost, name: None });

    // Variant F1-d: unknown Keyed in SECOND bringer of `adl_ns` even when first bringer already
    // satisfies liveness (`k_op` stays, `k_b` stays -> live, yet `k_ghost` must still fail).
    let r_second_bringer = HoldRow {
        class: HoldClass::HOp,
        site: 13,
        holder: None,
        routes: vec![adl_route(
            UnitRef::Keyed(k_op),
            vec![UnitRef::Keyed(k_b), UnitRef::Keyed(k_ghost)],
        )],
    };
    let err_b2 = run_custom(
        &[(k_op, "legacy::op"), (k_b, "legacy::B")],
        vec![],
        vec![],
        &[k_op, k_b],
        vec![r_second_bringer],
        "stay legacy::op\nstay legacy::B\n",
    )
    .unwrap_err();
    assert_eq!(err_b2, FoldError::UnitUnknown { key: k_ghost, name: None });

    // Variant F1-e: unknown Keyed in a SECOND non-winning route when first route is already live.
    let r_second_route = HoldRow {
        class: HoldClass::HOp,
        site: 14,
        holder: Some(UnitRef::Keyed(k_u)),
        routes: vec![
            adl_route(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(k_b)]),
            ord_ns_route(UnitRef::Keyed(k_ghost)),
        ],
    };
    let err_second_route = run_custom(
        &[(k_op, "legacy::op"), (k_u, "legacy::U"), (k_b, "legacy::B")],
        vec![],
        vec![],
        &[k_op, k_u, k_b],
        vec![r_second_route],
        "",
    )
    .unwrap_err();
    assert_eq!(err_second_route, FoldError::UnitUnknown { key: k_ghost, name: None });

    // Variant F1-f: owned entity in `OwnershipFact` (`is_unit: true`) absent from `MembersFact`.
    let k_no_mem = d(0x20);
    let r_no_mem = HoldRow {
        class: HoldClass::HOp,
        site: 15,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(k_no_mem)])],
    };
    let err_nm = run_custom(
        &[(k_op, "legacy::op"), (k_no_mem, "legacy::NoMember")],
        vec![],
        vec![],
        &[k_op],
        vec![r_no_mem],
        "",
    )
    .unwrap_err();
    assert_eq!(
        err_nm,
        FoldError::UnitUnknown { key: k_no_mem, name: Some("legacy::NoMember".to_owned()) }
    );

    // Variant F1-g: valid all-observer dependency unit (no MembersFact) succeeds and holds its
    // partner via S4Adl; a dependency non-unit (`is_unit: false`) fails closed with UnitUnknown.
    let k_dep_unit = d(0x30);
    let k_dep_member = d(0x31);
    let r_dep_ok = HoldRow {
        class: HoldClass::HOp,
        site: 16,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_dep_unit), vec![UnitRef::Keyed(k_b)])],
    };
    let out_dep = run_custom(
        &[(k_b, "legacy::B")],
        vec![owned(k_dep_unit, KeyKind::Function, "legacy::dep_op", true)],
        vec![],
        &[k_b],
        vec![r_dep_ok],
        "",
    )
    .unwrap();
    assert_eq!(out_dep.stay_set.get(&k_dep_unit), Some(&[StayReason::S1Dependency][..]));
    assert_eq!(out_dep.stay_set.get(&k_b), Some(&[StayReason::S4Adl][..]));

    let dep_non_unit = OwnershipEntry {
        key: k_dep_member,
        kind: KeyKind::Function,
        dependency: true,
        rebuilt_opening: false,
        is_unit: false,
        unit: Some(k_dep_unit),
        designator: None,
        designator_known: true,
        name: "legacy::DepClass::m".to_owned(),
        namespace_path: vec![b"legacy".to_vec()],
    };
    let r_dep_bad = HoldRow {
        class: HoldClass::HOp,
        site: 17,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_dep_member), vec![UnitRef::Keyed(k_b)])],
    };
    let err_dep_nu = run_custom(
        &[(k_b, "legacy::B")],
        vec![owned(k_dep_unit, KeyKind::Class, "legacy::DepClass", true), dep_non_unit],
        vec![],
        &[k_b],
        vec![r_dep_bad],
        "",
    )
    .unwrap_err();
    assert_eq!(
        err_dep_nu,
        FoldError::UnitUnknown { key: k_dep_member, name: Some("legacy::DepClass::m".to_owned()) }
    );

    // Variant F1-h: valid TU-local unit (`local_unit_key(raw, file)`) passes; raw unscoped key
    // or wrong-file scoped key fails closed with UnitUnknown.
    let raw_loc = d(0x40);
    let scoped_ok = local_unit_key(&raw_loc, b"/src/f1.h");
    let scoped_wrong = local_unit_key(&raw_loc, b"/src/other.h");
    let loc_ent = owned(raw_loc, KeyKind::Class, "legacy::(anon)::Loc", false);

    let r_loc_ok = HoldRow {
        class: HoldClass::HOp,
        site: 18,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(scoped_ok)])],
    };
    let out_loc = run_custom(
        &[(k_op, "legacy::op")],
        vec![],
        vec![loc_ent.clone()],
        &[k_op, scoped_ok],
        vec![r_loc_ok],
        "stay legacy::op\n",
    )
    .unwrap();
    assert_eq!(out_loc.stay_set.get(&scoped_ok), Some(&[StayReason::S4Adl][..]));

    for bad_loc in [raw_loc, scoped_wrong] {
        let r_loc_bad = HoldRow {
            class: HoldClass::HOp,
            site: 19,
            holder: None,
            routes: vec![adl_route(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(bad_loc)])],
        };
        let err_loc = run_custom(
            &[(k_op, "legacy::op")],
            vec![],
            vec![loc_ent.clone()],
            &[k_op, scoped_ok],
            vec![r_loc_bad],
            "",
        )
        .unwrap_err();
        assert_eq!(err_loc, FoldError::UnitUnknown { key: bad_loc, name: None });
    }

    // Variant F1-i (MF-1, kills MQ3): TU-local DEPENDENCY unit (e.g. a `static` operator in
    // a read-only header `/dep/d.h` under the root) with NO `MembersFact` is a valid fold unit:
    // the local key stays via `S1Dependency` and holds its moving partner via `S4Adl`.
    let raw_dep_loc = d(0x41);
    let scoped_dep_loc = local_unit_key(&raw_dep_loc, b"/dep/d.h");
    let dep_blob = FactBlob::new(
        b"/dep/d.h".to_vec(),
        vec![
            OwnershipFact {
                entities: Vec::new(),
                local: vec![owned(raw_dep_loc, KeyKind::Function, "legacy::(anon)::op", true)],
            }
            .into_row(),
        ],
    );
    let user_blob = FactBlob::new(
        b"/src/b.cpp".to_vec(),
        vec![
            OwnershipFact {
                entities: vec![owned(k_b, KeyKind::Class, "legacy::B", false)],
                local: Vec::new(),
            }
            .into_row(),
            members_row(&[k_b]),
            holds_row(vec![HoldRow {
                class: HoldClass::HOp,
                site: 5,
                holder: None,
                routes: vec![adl_route(UnitRef::Keyed(scoped_dep_loc), vec![UnitRef::Keyed(k_b)])],
            }]),
        ],
    );
    let mut dep_store = BTreeMap::new();
    let b_dep = put_blob(&mut dep_store, &dep_blob);
    let b_usr = put_blob(&mut dep_store, &user_blob);
    let dep_shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b_dep, b_usr])))] };
    let out_dep_loc = fold(
        &dep_shards,
        &dep_store,
        &NoFiles,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(out_dep_loc.stay_set.get(&scoped_dep_loc), Some(&[StayReason::S1Dependency][..]));
    assert_eq!(out_dep_loc.stay_set.get(&k_b), Some(&[StayReason::S4Adl][..]));
    assert!(
        out_dep_loc.stay_set.local_kept.is_empty(),
        "all-observer dep excluded from local_kept"
    );
}

/// WP-226 FR1 F2 (M9 killer): equal `(len, rank)` repairs where the canonically first route
/// (`bringers: [k1]`) yields the larger repair key `{k9}`, and the second route (`bringers: [k5]`)
/// yields `{k5}`. Least-key tie-breaking MUST choose `{k5}` and leave `k9` moving.
#[test]
fn adl_hold_least_key_not_first_route() {
    let (k1, k2, k5, k9) = (d(1), d(2), d(5), d(9));
    let units = [(k1, "legacy::A"), (k2, "legacy::B"), (k5, "legacy::C"), (k9, "legacy::D")];
    let r = HoldRow {
        class: HoldClass::HOp,
        site: 8,
        holder: None,
        routes: vec![
            adl_route(UnitRef::Keyed(k9), vec![UnitRef::Keyed(k1)]),
            adl_route(UnitRef::Keyed(k2), vec![UnitRef::Keyed(k5)]),
        ],
    };
    let out = fold_holds(b"/src/m9.h", &units, vec![], vec![r], "stay legacy::A\nstay legacy::B\n");
    assert_eq!(out.stay_set.get(&k5), Some(&[StayReason::S4Adl][..]));
    assert!(!out.stay_set.contains(&k9), "least key, not first route");
}

/// WP-226 FR1 F4 (F1-ADL Amendment A3): "outside the root" (`UnitRef::Fixed`, `σ = S`) holds
/// the keyed bringer under an inline root (`outer::legacy => acme` with `outer::f(legacy::B)`)
/// and holds the keyed holder under a nested root (`outer::f` called from `outer::legacy::u`).
#[test]
fn adl_hold_inline_root_fixed_found_holds_bringer() {
    let (k_b, k_u) = (d(1), d(2));
    // Inline root: `found: Fixed`, `bringers: [Keyed(k_b)]` -> bringer must stay as S4Adl.
    let r_inline = HoldRow {
        class: HoldClass::HOp,
        site: 4,
        holder: None,
        routes: vec![adl_route(UnitRef::Fixed, vec![UnitRef::Keyed(k_b)])],
    };
    let out_inline = fold_holds(b"/src/a3.h", &[(k_b, "legacy::B")], vec![], vec![r_inline], "");
    assert_eq!(out_inline.stay_set.get(&k_b), Some(&[StayReason::S4Adl][..]));

    // Nested root: `found: Fixed`, `holder: Keyed(k_u)` -> holder must stay as S4Adl.
    let r_nested = HoldRow {
        class: HoldClass::HOp,
        site: 12,
        holder: Some(UnitRef::Keyed(k_u)),
        routes: vec![ord_ns_route(UnitRef::Fixed)],
    };
    let out_nested = fold_holds(b"/src/a3.h", &[(k_u, "legacy::u")], vec![], vec![r_nested], "");
    assert_eq!(out_nested.stay_set.get(&k_u), Some(&[StayReason::S4Adl][..]));
}

/// WP-226 closing MF-2b (repro `zz_r226_batched_over_add`): §4.3 specifies batched per-step
/// evaluation against the step's immutable `ctx.stay_set` snapshot, independent of row order.
/// R1 needs `Z` alone; R2 (`bringers: [B, Z]` with `B < Z`) picks `B` in the same step
/// although `Z` (added by R1) would satisfy both.
#[test]
fn adl_hold_batched_over_add() {
    let (k_f, k_g, k_b, k_z) = (d(1), d(2), d(3), d(9));
    let units = [(k_f, "legacy::F"), (k_g, "legacy::G"), (k_b, "legacy::B"), (k_z, "legacy::Z")];
    let r1 = HoldRow {
        class: HoldClass::HOp,
        site: 1,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(k_f), vec![UnitRef::Keyed(k_z)])],
    };
    let r2 = HoldRow {
        class: HoldClass::HOp,
        site: 2,
        holder: None,
        routes: vec![adl_route(
            UnitRef::Keyed(k_g),
            vec![UnitRef::Keyed(k_b), UnitRef::Keyed(k_z)],
        )],
    };
    let out = fold_holds(
        b"/src/batch.h",
        &units,
        vec![],
        vec![r1, r2],
        "stay legacy::F\nstay legacy::G\n",
    );
    assert_eq!(out.stay_set.get(&k_z), Some(&[StayReason::S4Adl][..]));
    assert_eq!(
        out.stay_set.get(&k_b),
        Some(&[StayReason::S4Adl][..]),
        "batched per-step semantics (over-add) as specified in §4.3"
    );
}

/// WP-226 closing MF-2c (repro `zz_r226_udir_fixed_found_over_holds`): `ord_udir` with a
/// `Fixed` `found` (`using namespace ::ext;` inside `--from`) conservatively holds both the
/// moving directive `D` and the moving holder `u` because `σ(Fixed) = S` (sound over-hold).
#[test]
fn adl_hold_udir_fixed_found_over_holds() {
    let (k_dir, k_holder) = (d(1), d(2));
    let r = HoldRow {
        class: HoldClass::HOp,
        site: 3,
        holder: Some(UnitRef::Keyed(k_holder)),
        routes: vec![ord_udir_route(UnitRef::Fixed, UnitRef::Keyed(k_dir))],
    };
    let out = fold_holds(
        b"/src/udir_fix.h",
        &[(k_dir, "legacy::D"), (k_holder, "legacy::u")],
        vec![],
        vec![r],
        "",
    );
    assert_eq!(out.stay_set.get(&k_dir), Some(&[StayReason::S4Adl][..]));
    assert_eq!(out.stay_set.get(&k_holder), Some(&[StayReason::S4Adl][..]));
}

// ---------------------------------------------------------------------------
// WP-193 package K2: the reading guard (WA-K1) and the completeness check
// (`spec/migrate.md` §4.3). Blobs here carry the `ReadingFact` the test writes,
// stored as is (`put_raw`), not the one `put_blob` derives.
// ---------------------------------------------------------------------------

fn put_raw(store: &mut BTreeMap<Digest, Vec<u8>>, blob: &FactBlob) -> Digest {
    let bytes = blob.to_bytes();
    let id = content_digest(&bytes);
    store.entry(id).or_insert(bytes);
    id
}

/// An instance skipping `skipped` with a role row at each of `openings`: the
/// role of the blob's opening there (placeholders, [`build_reading`]).
fn inst(skipped: &[(u64, u64)], openings: &[u64]) -> TInst {
    let placeholder = |open: u64| {
        (
            Vec::new(),
            OpeningRole {
                open,
                component: (0, 1),
                path: 0,
                name: None,
                spelled: false,
                inline: false,
                in_included_root: false,
                under_from: false,
                complete: None,
            },
        )
    };
    TInst {
        opaque: false,
        skipped: skipped.to_vec(),
        roles: openings.iter().copied().map(placeholder).collect(),
    }
}

fn opaque_inst() -> TInst {
    TInst { opaque: true, skipped: Vec::new(), roles: Vec::new() }
}

/// A blob of `/src/x.h` with `openings` (if any; named, [`named`]) and a reading
/// of `instances`.
fn x_reading_blob(
    store: &mut BTreeMap<Digest, Vec<u8>>,
    openings: Vec<NamespaceOpening>,
    instances: Vec<TInst>,
) -> Digest {
    let openings: Vec<NamespaceOpening> = openings.into_iter().map(named).collect();
    let reading = build_reading(&openings, instances);
    let mut rows = Vec::new();
    if !openings.is_empty() {
        rows.push(MembersFact { openings, outside: Vec::new() }.into_row());
    }
    rows.push(reading.into_row());
    rows.sort_by_key(|r| r.kind);
    put_raw(store, &FactBlob::new(b"/src/x.h".to_vec(), rows))
}

/// `x.h`'s root `legacy` opening at 0..111 holding one mover.
fn root_x(k: Digest) -> NamespaceOpening {
    opening_at(&["legacy"], 0, 18, 110, &[(51, 71, k)], false)
}

fn two_observers(a: Digest, b: Digest) -> VecShards {
    VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![a]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b]))),
        ],
    }
}

fn counter(out: &FoldOutput, name: &str) -> u64 {
    out.counters.iter().find(|c| c.name == name).map_or(u64::MAX, |c| c.value)
}

fn root_refusals(out: &FoldOutput) -> Vec<(u64, u64, BlockRefusalKind, Vec<Digest>)> {
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    fp.blocks[0].refusals.iter().map(|r| (r.lo, r.hi, r.kind, r.pins.clone())).collect()
}

/// (S): a reading whose skipped group holds the whole extent accounts for the
/// block; one whose group holds only part of it (the header) lexes the rest and
/// records nothing there: unaccounted. Kills "drop (S)".
#[test]
fn k2_a_reading_skipping_the_whole_extent_accounts_and_a_partial_skip_does_not() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst(&[], &[0])]);
    let b = x_reading_blob(&mut store, Vec::new(), vec![inst(&[(0, 111)], &[])]);
    let files = blank_x(110);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(root_refusals(&out).is_empty(), "{:?}", out.notes);
    assert_eq!(counter(&out, "m4.fold.unaccounted"), 0);
    assert_eq!(counter(&out, "m4.fold.opaque_reading"), 0);

    // Only the header skipped (`#if 0 namespace legacy { #endif`): the body is lexed.
    let b = x_reading_blob(&mut store, Vec::new(), vec![inst(&[(0, 18)], &[])]);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::IncludeSplit, vec![k])]);
    assert_eq!(counter(&out, "m4.fold.unaccounted"), 1);
    assert!(
        out.notes.iter().any(|n| n.contains("refuse(include_split)")
            && n.contains("lexes the opening's text and records no opening there")),
        "{:?}",
        out.notes
    );
    // The skipped group ends one byte short of the close: lexed.
    let b = x_reading_blob(&mut store, Vec::new(), vec![inst(&[(0, 110)], &[])]);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out).len(), 1);
    // Two adjacent skipped groups tile the extent but no one group holds it: lexed
    // (the `#else` between them is a directive the reading lexes).
    let b = x_reading_blob(&mut store, Vec::new(), vec![inst(&[(0, 60), (60, 111)], &[])]);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out).len(), 1);
}

/// (A) holds per instance: one inclusion recording the opening does not account
/// for another inclusion of the same blob that lexes it silently. Kills "drop
/// (A)'s instance count".
#[test]
fn k2_each_instance_of_a_blob_must_account_for_the_block() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst(&[], &[0]), inst(&[], &[])]);
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
    let files = blank_x(110);
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::IncludeSplit, vec![k])]);
    assert!(out.notes.iter().any(|n| n.contains("reading 1 of observer")), "{:?}", out.notes);
    // Both instances record it (a header read twice the same way): renamed.
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst(&[], &[0]), inst(&[], &[0])]);
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(root_refusals(&out).is_empty(), "{:?}", out.notes);
    // The second records an opening elsewhere (a nested one) but not this one.
    // (Both record the nested one, whose block row the blob holds: a complete
    // role row with no block row is a malformed blob, re-check l finding 4.)
    let nested = opening_at(&["legacy", "v2"], 29, 43, 75, &[], false);
    let a = x_reading_blob(
        &mut store,
        vec![root_x(k), nested],
        vec![inst(&[], &[0, 29]), inst(&[], &[29])],
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out).len(), 1);
}

/// An opaque reading (an import, an `#embed`, a gap in the record) refuses with
/// the `kiln/` cause, whatever else the blob records. Kills "treat an opaque
/// reading as skipped".
#[test]
fn k2_an_opaque_reading_refuses_with_the_kiln_cause() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst(&[], &[0])]);
    let opaque = opaque_inst();
    let b = x_reading_blob(&mut store, Vec::new(), vec![opaque.clone()]);
    let files = blank_x(110);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::IncludeSplit, vec![k])]);
    assert_eq!(counter(&out, "m4.fold.opaque_reading"), 1);
    assert_eq!(counter(&out, "m4.fold.unaccounted"), 0);
    assert!(
        out.notes.iter().any(|n| n.contains("cause kiln/per-inclusion-reading")),
        "{:?}",
        out.notes
    );
    // In the recording blob itself (an `#embed` of the file in the unit that
    // includes it).
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst(&[], &[0]), opaque]);
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out).len(), 1);
    assert_eq!(counter(&out, "m4.fold.opaque_reading"), 1);
}

/// The name token joins the tuple: two readings recording the opening at one
/// offset with the name at different ranges refuse. Kills "drop the name range
/// from the tuple".
#[test]
fn k2_the_name_range_must_agree() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let named = |lo: u64, hi: u64| NamespaceOpening { name: Some((lo, hi)), ..root_x(k) };
    let a = x_reading_blob(&mut store, vec![named(10, 16)], vec![inst(&[], &[0])]);
    let b = x_reading_blob(&mut store, vec![named(10, 16)], vec![inst(&[], &[0])]);
    let files = blank_x(110);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(root_refusals(&out).is_empty(), "{:?}", out.notes);
    let b = x_reading_blob(&mut store, vec![named(11, 17)], vec![inst(&[], &[0])]);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::IncludeSplit, vec![k])]);
    assert!(
        out.notes.iter().any(|n| n.contains("record different roles there (name range)")),
        "{:?}",
        out.notes
    );
    // A named and an unnamed record of one offset disagree too.
    let b = x_reading_blob(&mut store, vec![root_x(k)], vec![inst(&[], &[0])]);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out).len(), 1);
}

/// A nested block some reading lexes silently refuses at the root, `Mixed`
/// included, pinning the root's subtree movers; with every mover pinned the
/// root is kept whole (`AllStayers` without runs is not checked) and the loop
/// converges. Kills "skip the check for `Mixed`".
#[test]
fn k2_a_mixed_root_refuses_and_an_all_stayers_one_is_kept() {
    let (k_m, k_s) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let both = vec![
        opening_at(&["legacy"], 0, 18, 110, &[(80, 90, k_s)], false),
        opening_at(&["legacy", "v2"], 29, 43, 75, &[(51, 71, k_m)], false),
    ];
    let a = x_reading_blob(&mut store, both, vec![inst(&[], &[0, 29])]);
    // Observer B reads the root and not `v2`'s opening (its bytes are a class).
    let b = x_reading_blob(
        &mut store,
        vec![opening_at(&["legacy"], 0, 18, 110, &[(80, 90, k_s)], false)],
        vec![inst(&[], &[0])],
    );
    let files = blank_x(110);
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_s];
    let out = fold(&two_observers(a, b), &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::Mixed);
    // WP-252: rule H-F beside it (the stayer is in no run of the refused root).
    assert_eq!(
        root_refusals(&out),
        vec![
            (0, 111, BlockRefusalKind::IncludeSplit, vec![k_m]),
            (0, 111, BlockRefusalKind::StayNotHonoured, vec![k_m]),
        ]
    );
    assert!(fp.blocks.iter().all(|b| b.runs.is_empty()), "{fp:?}");
    // The refusal's pins applied: nothing moves, nothing is checked, nothing refuses.
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_s, k_m];
    let out = fold(&two_observers(a, b), &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert!(fp.blocks.iter().all(|b| b.refusals.is_empty() && b.runs.is_empty()), "{fp:?}");
    assert!(fp.blocks.iter().all(|b| b.disposition == BlockDisposition::AllStayers));
    assert_eq!(counter(&out, "m4.fold.unaccounted"), 0);
}

/// A `Mixed` block that another reading lexes and records nothing at is
/// unaccounted itself (no `AllMovers` child carries the refusal): the root
/// refuses with its movers and writes no run. Kills "skip the check for
/// `Mixed`" (M7).
#[test]
fn k2_a_mixed_block_read_silently_refuses() {
    let (k_m, k_s) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let root = opening_at(&["legacy"], 0, 18, 110, &[(20, 40, k_m), (60, 80, k_s)], false);
    let a = x_reading_blob(&mut store, vec![root], vec![inst(&[], &[0])]);
    // Observer B lexes the same bytes and records no opening (a class head there).
    let b = x_reading_blob(&mut store, Vec::new(), vec![inst(&[], &[])]);
    let files = blank_x(110);
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k_s];
    let out = fold(&two_observers(a, b), &store, &files, &mut opts).unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::Mixed);
    // WP-252: rule H-F beside it (the stayer is in no run of the refused root).
    assert_eq!(
        root_refusals(&out),
        vec![
            (0, 111, BlockRefusalKind::IncludeSplit, vec![k_m]),
            (0, 111, BlockRefusalKind::StayNotHonoured, vec![k_m]),
        ]
    );
    assert!(fp.blocks.iter().all(|b| b.runs.is_empty()), "{fp:?}");
    assert_eq!(counter(&out, "m4.fold.unaccounted"), 1);
}

/// An unaccounted block with no mover anywhere (every member pinned, or none):
/// no refusal with an empty pin set, no loop; the block is kept as written.
#[test]
fn k2_an_unaccounted_block_with_no_mover_is_kept_whole() {
    let mut store = BTreeMap::new();
    let a = x_reading_blob(
        &mut store,
        vec![opening_at(&["legacy"], 0, 18, 110, &[], false)],
        vec![inst(&[], &[0])],
    );
    let b = x_reading_blob(&mut store, Vec::new(), vec![inst(&[], &[])]);
    let files = blank_x(110);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    assert!(
        fp.blocks.iter().all(|b| b.refusals.iter().all(|r| !r.pins.is_empty())),
        "no empty pin set: {fp:?}"
    );
    assert!(fp.blocks.iter().all(|b| b.runs.is_empty()), "{fp:?}");
}

fn shard_with_inputs(observer: Digest, blobs: Vec<Digest>, inputs: Option<Vec<&str>>) -> Vec<u8> {
    let mut blobs = blobs;
    blobs.sort();
    blobs.dedup();
    let facts = Some(Facts { rule: rule(), pp_complete: true, blobs });
    let mut shard = shard_value(observer, Phase::Map, facts, None);
    shard.inputs = inputs.map(|ps| {
        ps.into_iter()
            .map(|p| FileRef { path: p.as_bytes().to_vec(), size: 1, content: d(0xee) })
            .collect()
    });
    shard.to_bytes()
}

fn src_owned() -> slip_model::transform::Ownership {
    slip_model::transform::Ownership {
        owned: vec![b"/src".to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    }
}

fn freeze_test_blob(
    store: &mut BTreeMap<Digest, Vec<u8>>,
    path: &[u8],
    ownership: &OwnershipFact,
    members: &[Digest],
    refs: &OwnedRefsFact,
    extra: Option<FactRow>,
) -> Digest {
    let mut rows = vec![ownership.into_row(), members_row(members)];
    rows.extend(extra);
    rows.push(refs.into_row());
    put_blob(store, &FactBlob::new(path.to_vec(), rows))
}

fn freeze_test_failure(main_file: &[u8], round: u64) -> FrozenMapFailure {
    FrozenMapFailure { main_file: main_file.to_vec(), round, cause: "map refused".to_owned() }
}

/// Design 11 T5 (§4.3): an observer shares its header with a mapped reader.
/// Its own file declares a unit and a member, and names a call and a namespace
/// witness. Policy moves cannot override S8. S7 propagates from the call.
#[test]
fn wp333_frozen_readers_seed_only_unvouched_files() {
    let mut store = BTreeMap::new();
    let (decl, class, call, witness, header_ref, header_decl, tied, member, raw) =
        (d(1), d(2), d(3), d(4), d(5), d(6), d(7), d(8), d(9));
    let local_a = local_unit_key(&raw, b"/src/a.cpp");
    let local_b = local_unit_key(&raw, b"/src/b.cpp");
    let named = |id, name| owned(id, KeyKind::Function, name, false);
    let a = freeze_test_blob(
        &mut store,
        b"/src/a.cpp",
        &OwnershipFact {
            entities: vec![
                named(decl, "legacy::decl()"),
                OwnershipEntry {
                    is_unit: false,
                    unit: Some(class),
                    ..named(member, "legacy::Class::member()")
                },
            ],
            local: vec![named(raw, "legacy::local()")],
        },
        &[decl, local_a],
        &OwnedRefsFact { units: vec![call, witness], incomplete: true },
        None,
    );
    let b = freeze_test_blob(
        &mut store,
        b"/src/b.cpp",
        &OwnershipFact { entities: Vec::new(), local: vec![named(raw, "legacy::local()")] },
        &[local_b],
        &OwnedRefsFact { units: vec![call], incomplete: false },
        None,
    );
    let header = freeze_test_blob(
        &mut store,
        b"/src/shared.h",
        &OwnershipFact {
            entities: vec![
                owned(class, KeyKind::Class, "legacy::Class", false),
                named(call, "legacy::call()"),
                named(witness, "legacy::detail::first()"),
                named(header_ref, "legacy::header_ref()"),
                named(header_decl, "legacy::header_decl()"),
                named(tied, "legacy::tied()"),
            ],
            local: Vec::new(),
        },
        &[class, call, witness, header_ref, header_decl, tied],
        &OwnedRefsFact { units: vec![header_ref], incomplete: false },
        Some(
            PrimariesFact { links: vec![PrimaryLink { dependent: tied, primary: call }] }
                .into_row(),
        ),
    );
    let (first, second) = (d(0x10), d(0x20));
    let shard = |id, file, blob| {
        (id, Some(shard_with_inputs(id, vec![blob, header], Some(vec![file, "/src/shared.h"]))))
    };
    let mut shards =
        VecShards { items: vec![shard(first, "/src/a.cpp", a), shard(second, "/src/b.cpp", b)] };
    let mut opts = FoldOptions::new(rule(), src_owned(), Wraps::Wired, Derived::Wired);
    opts.policy = Policy::parse(&format!("moves @{decl}\n")).unwrap();
    let control = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert_eq!(counter(&control, "m4.fold.movers"), 9);
    assert_eq!(counter(&control, "m4.fold.s8_units"), 0);
    opts.frozen.insert(first, freeze_test_failure(b"/src/a.cpp", 2));
    let frozen = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    for unit in [decl, class, call, witness, local_a] {
        assert_eq!(frozen.stay_set.get(&unit), Some(&[StayReason::S8Frozen][..]), "{unit}");
    }
    assert_ne!(frozen.stay_set.get(&member), Some(&[StayReason::S8Frozen][..]));
    assert_eq!(frozen.stay_set.get(&tied), Some(&[StayReason::S7Primary][..]));
    for unit in [header_decl, header_ref, local_b] {
        assert!(!frozen.stay_set.contains(&unit), "{unit} has a mapped reader");
    }
    assert_eq!(counter(&frozen, "m4.fold.movers"), 3);
    assert_eq!(counter(&frozen, "m4.fold.s8_units"), 5);
    let entry = &frozen.frozen_explain.observers[0];
    assert_eq!(entry.units[&witness], "legacy::detail::first()");
    assert_eq!(entry.files.len(), 1);
    assert_eq!(entry.files[0].path, b"/src/a.cpp");
    assert_eq!(entry.files[0].incomplete_blobs, BTreeSet::from([a]));
    assert_eq!(entry.marginal_units, 5);
    let explanation = frozen.frozen_explain.to_text();
    assert!(explanation.contains("first_failed=2\tcause=\"map refused\"\tunits=5\tmarginal=5"));
    assert!(explanation.ends_with("totals\tmovers=3\tstayers=6\ts8_units=5\n"));

    // Change only the arrival order of the same survey shards.
    shards.items.reverse();
    let reordered = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert_eq!(frozen.root_digest, reordered.root_digest);
    assert_eq!(frozen.frozen_explain, reordered.frozen_explain);

    // If the remaining reader freezes, the shared header also becomes unvouched.
    opts.frozen.insert(second, freeze_test_failure(b"/src/b.cpp", 3));
    let both = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert_eq!(counter(&both, "m4.fold.movers"), 0);
    assert_eq!(counter(&both, "m4.fold.s8_units"), 9);
    assert_eq!(both.frozen_explain.observers[0].observer, first);
    assert_eq!(both.frozen_explain.observers[0].marginal_units, 2);
    assert_eq!(both.frozen_explain.observers[1].marginal_units, 1);
}

#[test]
fn frozen_report_orders_tied_paths_and_lists_inputs_without_seed_blobs() {
    let mut store = BTreeMap::new();
    let declaring = |store: &mut BTreeMap<_, _>, file: &str, key, name| {
        freeze_test_blob(
            store,
            file.as_bytes(),
            &OwnershipFact {
                entities: vec![owned(key, KeyKind::Function, name, false)],
                local: Vec::new(),
            },
            &[key],
            &OwnedRefsFact { units: vec![key], incomplete: false },
            None,
        )
    };
    let (z, a) = (d(0x10), d(0x20));
    let z_file = "/src/z.cpp";
    let a_file = "/src/a.cpp";
    let empty_header = "/src/reading-only.h";
    let z_blob = declaring(&mut store, z_file, d(1), "legacy::z()");
    let a_blob = declaring(&mut store, a_file, d(2), "legacy::a()");
    let header = put_raw(
        &mut store,
        &FactBlob::new(
            empty_header.as_bytes().to_vec(),
            vec![build_reading(&[], vec![inst(&[], &[])]).into_row()],
        ),
    );
    let shards = VecShards {
        items: vec![
            (z, Some(shard_with_inputs(z, vec![z_blob], Some(vec![z_file])))),
            (a, Some(shard_with_inputs(a, vec![a_blob, header], Some(vec![a_file, empty_header])))),
        ],
    };
    let mut options = FoldOptions::new(rule(), src_owned(), Wraps::Wired, Derived::Wired);
    options.frozen.insert(z, freeze_test_failure(z_file.as_bytes(), 1));
    options.frozen.insert(a, freeze_test_failure(a_file.as_bytes(), 2));
    let result = fold(&shards, &store, &NoFiles, &mut options).unwrap();
    let choices = &result.frozen_explain.observers;
    assert_eq!(
        choices.iter().map(|choice| (choice.observer, choice.marginal_units)).collect::<Vec<_>>(),
        [(a, 1), (z, 1)]
    );
    assert_eq!(
        choices[0].files.iter().map(|file| file.path.as_slice()).collect::<Vec<_>>(),
        [a_file.as_bytes(), empty_header.as_bytes()]
    );
    assert_eq!(choices[1].files[0].path, z_file.as_bytes());
    assert!(choices[0].files[1].incomplete_blobs.is_empty());
}

#[test]
fn wp333_frozen_reader_does_not_seed_from_another_readers_input() {
    let mut store = BTreeMap::new();
    let mut owned_blob = |file, key, name| {
        freeze_test_blob(
            &mut store,
            file,
            &OwnershipFact {
                entities: vec![owned(key, KeyKind::Function, name, false)],
                local: Vec::new(),
            },
            &[key],
            &OwnedRefsFact { units: vec![key], incomplete: false },
            None,
        )
    };
    let (first, second, mapped) = (d(1), d(2), d(3));
    let (a_key, b_key, c_key) = (d(0x10), d(0x20), d(0x30));
    let a = owned_blob(b"/src/a.cpp", a_key, "legacy::a()");
    let b = owned_blob(b"/src/b.cpp", b_key, "legacy::b()");
    let c = owned_blob(b"/src/c.cpp", c_key, "legacy::c()");
    let extra = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/b.cpp".to_vec(),
            vec![OwnedRefsFact { units: vec![c_key], incomplete: true }.into_row()],
        ),
    );
    let shard = |id, file, blobs| (id, Some(shard_with_inputs(id, blobs, Some(vec![file]))));
    let shards = VecShards {
        items: vec![
            shard(first, "/src/a.cpp", vec![a, extra]),
            shard(second, "/src/b.cpp", vec![b]),
            shard(mapped, "/src/c.cpp", vec![c]),
        ],
    };
    let mut opts = FoldOptions::new(rule(), src_owned(), Wraps::Wired, Derived::Wired);
    opts.frozen.insert(first, freeze_test_failure(b"/src/a.cpp", 1));
    opts.frozen.insert(second, freeze_test_failure(b"/src/b.cpp", 1));
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert!(!out.stay_set.contains(&c_key), "a non-owned input must not seed S8");
    assert_eq!(out.stay_set.get(&a_key), Some(&[StayReason::S8Frozen][..]));
    assert_eq!(out.stay_set.get(&b_key), Some(&[StayReason::S8Frozen][..]));
    let example = |id| out.frozen_explain.observers.iter().find(|e| e.observer == id).unwrap();
    assert!(example(first).files.iter().all(|file| file.path != b"/src/b.cpp"));
    assert!(example(second).files.iter().any(|file| file.path == b"/src/b.cpp"));
    assert_eq!(counter(&out, "m4.fold.movers"), 1);
}

/// Completeness: every owned input of a shard has a blob with a reading, or the
/// fold fails `MissingReading` (a missing row would read as "did not read the
/// file"). Kills "skip the completeness check" and "write no blob for a file
/// with no openings".
#[test]
fn k2_an_owned_input_with_no_reading_fails_missing_reading() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst(&[], &[0])]);
    let y = put_raw(
        &mut store,
        &FactBlob::new(
            b"/src/y.h".to_vec(),
            vec![build_reading(&[], vec![inst(&[], &[])]).into_row()],
        ),
    );
    let files = blank_x(110);
    let run = |blobs: Vec<Digest>, inputs: Option<Vec<&str>>, own: bool| {
        let shards =
            VecShards { items: vec![(d(0x10), Some(shard_with_inputs(d(0x10), blobs, inputs)))] };
        let mut opts = FoldOptions::new(
            rule(),
            if own { src_owned() } else { no_owned() },
            Wraps::Wired,
            Derived::Unwired,
        );
        fold(&shards, &store, &files, &mut opts).map(|_| ())
    };
    // `y.h` is read, owned, has no opening: its blob holds only the reading.
    assert!(run(vec![a, y], Some(vec!["/dep/z.h", "/src/x.h", "/src/y.h"]), true).is_ok());
    // Its blob missing: refused at fold.
    let err = run(vec![a], Some(vec!["/src/x.h", "/src/y.h"]), true).unwrap_err();
    assert!(matches!(&err, FoldError::MissingReading { file, .. } if file == b"/src/y.h"), "{err}");
    assert!(err.to_string().contains("an owned input has no reading"), "{err}");
    // A read-only input needs no reading.
    assert!(run(vec![a], Some(vec!["/dep/z.h", "/src/x.h"]), true).is_ok());
    // A shard that lists no inputs cannot show completeness.
    let err = run(vec![a, y], None, true).unwrap_err();
    assert!(err.to_string().contains("the shard lists no inputs"), "{err}");
    // An ownership that owns neither input needs no reading of them (K3: there is
    // no "no ownership" any more, review K finding 8).
    assert!(run(vec![a], Some(vec!["/src/x.h", "/src/y.h"]), false).is_ok());
    // ... but still a list of inputs.
    let err = run(vec![a], None, false).unwrap_err();
    assert!(err.to_string().contains("the shard lists no inputs"), "{err}");
}

/// A blob recording an opening with no `ReadingFact` row fails `MissingReading`
/// whatever the options.
#[test]
fn k2_a_blob_with_openings_and_no_reading_fails() {
    let mut store = BTreeMap::new();
    let a = put_raw(
        &mut store,
        &FactBlob::new(
            b"/src/x.h".to_vec(),
            vec![MembersFact { openings: vec![root_x(d(1))], outside: Vec::new() }.into_row()],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
    let err = fold(
        &shards,
        &store,
        &blank_x(110),
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap_err();
    assert!(matches!(err, FoldError::MissingReading { .. }), "{err}");
    assert!(err.to_string().contains("a blob records a namespace opening and no reading"), "{err}");
}

// ---------------------------------------------------------------------------
// WP-193 package K3: the role rows and (A′) (design revisit 2026-12-01 §3.2,
// `spec/migrate.md` §4.3). The class: a cross-reading agreement check that
// compares less than the role the edit assumes.
// ---------------------------------------------------------------------------

/// A complete, spelled role row of `path` at `open`, component `comp`, named
/// `name`.
fn role(path: &[&str], open: u64, comp: (u64, u64), name: Option<(u64, u64)>) -> TRole {
    (
        path.iter().map(|c| c.as_bytes().to_vec()).collect(),
        OpeningRole {
            open,
            component: comp,
            path: 0,
            name,
            spelled: name.is_some(),
            inline: false,
            in_included_root: false,
            under_from: false,
            complete: None,
        },
    )
}

/// An instance lexing everything with `roles`.
fn inst_roles(roles: Vec<TRole>) -> TInst {
    TInst { opaque: false, skipped: Vec::new(), roles }
}

/// The root role every recording reading of `root_x` writes.
fn root_role() -> TRole {
    role(&["legacy"], 0, (0, 1), Some((0, 1)))
}

fn refusal_notes(out: &FoldOutput) -> Vec<&String> {
    out.notes.iter().filter(|n| n.contains("refuse(")).collect()
}

/// q2-9e at the fold: another reading has an opening at the offset, of another
/// namespace (`other::legacy`, the includer wraps the header). The offset alone
/// agrees; the path does not. Kills "drop the path comparison" and "(A′)
/// checks the offset only".
#[test]
fn k3_a_reading_with_another_path_at_the_offset_is_unaccounted() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst_roles(vec![root_role()])]);
    // The includer's reading writes a view (no members) for its complete row.
    let view = NamespaceOpening {
        in_included_root: true,
        ..opening_at(&["other", "legacy"], 0, 18, 110, &[], false)
    };
    let b = x_reading_blob(
        &mut store,
        vec![view],
        vec![inst_roles(vec![role(&["other", "legacy"], 0, (0, 1), Some((0, 1)))])],
    );
    let files = blank_x(110);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::IncludeSplit, vec![k])]);
    assert_eq!(counter(&out, "m4.fold.unaccounted"), 1);
    assert!(
        refusal_notes(&out).iter().any(|n| n.contains("record different roles there (path)")),
        "{:?}",
        out.notes
    );
    // The same path in both: accounted.
    let b = x_reading_blob(&mut store, vec![root_x(k)], vec![inst_roles(vec![root_role()])]);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(root_refusals(&out).is_empty(), "{:?}", out.notes);
    assert_eq!(counter(&out, "m4.fold.unaccounted"), 0);
}

/// A reading with the same path and name at the offset whose row did not
/// write the block row (a linkage block around the include, a brace from
/// another file) is not shown to read the block's members: unaccounted, the
/// note naming the reason. Kills "drop `complete`".
#[test]
fn k3_a_reading_with_an_incomplete_role_is_unaccounted() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst_roles(vec![root_role()])]);
    let files = blank_x(110);
    for gap in [RoleGap::LinkageBlock, RoleGap::BraceElsewhere, RoleGap::OffsetShared] {
        let (path, row) = root_role();
        let b = x_reading_blob(
            &mut store,
            Vec::new(),
            vec![inst_roles(vec![(path, OpeningRole { complete: Some(gap), ..row })])],
        );
        let out = fold(
            &two_observers(a, b),
            &store,
            &files,
            &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
        )
        .unwrap();
        assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::IncludeSplit, vec![k])]);
        let want = format!("an incomplete role ({})", gap.name());
        assert!(refusal_notes(&out).iter().any(|n| n.contains(&want)), "{gap:?}: {:?}", out.notes);
    }
    // In the recording blob itself: an incomplete second row at the offset.
    let (path, row) = root_role();
    let shared = (path, OpeningRole { complete: Some(RoleGap::OffsetShared), ..row });
    let a =
        x_reading_blob(&mut store, vec![root_x(k)], vec![inst_roles(vec![root_role(), shared])]);
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out).len(), 1, "{:?}", out.notes);
}

/// The lists at the offset must be equal: a reading whose list is a subset of
/// another's (a plain `namespace legacy {` against `namespace legacy::a {` at
/// the same bytes) refuses, in either order. Kills "list equality weakened to
/// contains".
#[test]
fn k3_role_lists_must_be_equal() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let nested = vec![root_role(), role(&["legacy", "a"], 0, (1, 2), Some((8, 9)))];
    let mut nested0 = nested.clone();
    nested0[0].1.component = (0, 2);
    let plain = vec![root_role()];
    // The block row each list's writer writes (re-check l finding 4: a complete
    // role row has one): `namespace legacy::a {` keeps its innermost component.
    let inner = NamespaceOpening {
        macro_placements: Vec::new(),
        namespace_path: vec![b"legacy".to_vec(), b"a".to_vec()],
        name: Some((8, 9)),
        ..root_x(k)
    };
    let files = blank_x(110);
    let blob = |store: &mut BTreeMap<Digest, Vec<u8>>, l: &Vec<TRole>| {
        let ops = if l.iter().any(|(p, _)| p.len() == 2) {
            if l.iter().any(|(_, r)| r.component == (0, 1)) {
                vec![root_x(k), inner.clone()]
            } else {
                vec![inner.clone()]
            }
        } else {
            vec![root_x(k)]
        };
        x_reading_blob(store, ops, vec![inst_roles(l.clone())])
    };
    for (la, lb) in [(nested0.clone(), plain.clone()), (plain.clone(), nested0.clone())] {
        let a = blob(&mut store, &la);
        let b = blob(&mut store, &lb);
        let out = fold(
            &two_observers(a, b),
            &store,
            &files,
            &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
        )
        .unwrap();
        assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::IncludeSplit, vec![k])]);
        assert!(
            refusal_notes(&out).iter().any(|n| n.contains("the number of components")),
            "{:?}",
            out.notes
        );
    }
    // A true subset: the plain list against the plain list plus one more complete
    // row at the offset, in either order (the mutant "contains" accepts these).
    let mut superset = plain.clone();
    superset.push(role(&["legacy", "a"], 0, (1, 2), Some((8, 9))));
    for (la, lb) in [(plain.clone(), superset.clone()), (superset, plain.clone())] {
        let a = blob(&mut store, &la);
        let b = blob(&mut store, &lb);
        let out = fold(
            &two_observers(a, b),
            &store,
            &files,
            &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
        )
        .unwrap();
        assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::IncludeSplit, vec![k])]);
    }
    // Same count, another component index at the offset.
    let a = blob(&mut store, &plain);
    let mut other = plain.clone();
    other[0].1.component = (0, 2);
    let b = blob(&mut store, &other);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out).len(), 1, "{:?}", out.notes);
    assert!(refusal_notes(&out).iter().any(|n| n.contains("(component)")), "{:?}", out.notes);
    // Equal nested lists in both: accounted.
    let a = blob(&mut store, &nested0);
    let b = blob(&mut store, &nested0);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(root_refusals(&out).is_empty(), "{:?}", out.notes);
}
/// The name of `--from` must be spelled in the file in every reading: spelled
/// in one and macro-made in another (`#define legacy legacy` in one includer)
/// refuses `include_split`; macro-made in every reading refuses `macro_body`
/// (cause `kiln/token-uses`). Kills "drop `spelled`".
#[test]
fn k3_the_name_must_be_spelled_in_every_reading() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let (path, row) = root_role();
    let unspelled = (path, OpeningRole { spelled: false, ..row });
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst_roles(vec![root_role()])]);
    let b = x_reading_blob(&mut store, vec![root_x(k)], vec![inst_roles(vec![unspelled.clone()])]);
    let files = blank_x(110);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::IncludeSplit, vec![k])]);
    assert!(refusal_notes(&out).iter().any(|n| n.contains("(spelled)")), "{:?}", out.notes);
    // Unspelled in every reading: the name is a macro's token.
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst_roles(vec![unspelled.clone()])]);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::MacroBody, vec![k])]);
    assert_eq!(counter(&out, "m4.fold.macro_name"), 1);
    assert_eq!(counter(&out, "m4.fold.unaccounted"), 0);
    assert!(
        refusal_notes(&out)
            .iter()
            .any(|n| n.contains("refuse(macro_body)") && n.contains("cause kiln/token-uses")),
        "{:?}",
        out.notes
    );
    // A single reading counts too.
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::MacroBody, vec![k])]);
    // An unspelled row of a nested namespace (not `--from`) is not an edit site.
    let nested = (
        vec![b"legacy".to_vec(), b"v2".to_vec()],
        OpeningRole { open: 29, spelled: false, name: Some((29, 30)), ..root_role().1 },
    );
    let both = vec![root_x(k), opening_at(&["legacy", "v2"], 29, 43, 75, &[], false)];
    let a = x_reading_blob(&mut store, both, vec![inst_roles(vec![root_role(), nested])]);
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(refusal_notes(&out).is_empty(), "{:?}", out.notes);
}

/// A root whose braces a macro writes and that every reading owns refuses
/// `macro_body` at the basis with its movers, as a read-only one does: no
/// rename through the macro body until 193-G2 (I-b, cause `kiln/token-uses`).
/// Kills "restore the fold's `owned_movers` exemption".
#[test]
fn k3_an_owned_macro_root_refuses_macro_body() {
    let k = d(1);
    let mut store = BTreeMap::new();
    // `body_lo == open_offset`: the `{` comes from the macro's expansion.
    let root = NamespaceOpening {
        owned_macro: true,
        ..opening_at(&["legacy"], 0, 0, 110, &[(51, 71, k)], false)
    };
    let a = x_reading_blob(&mut store, vec![root.clone()], vec![inst(&[], &[0])]);
    let b = x_reading_blob(&mut store, vec![root], vec![inst(&[], &[0])]);
    let files = blank_x(110);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out), vec![(0, 111, BlockRefusalKind::MacroBody, vec![k])]);
    // Pinned: nothing moves, nothing refuses.
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.pins = vec![k];
    let out = fold(&two_observers(a, b), &store, &files, &mut opts).unwrap();
    assert!(root_refusals(&out).is_empty(), "{:?}", out.notes);
}

/// One writer writes both rows: a block row whose blob has no complete role row
/// with its offset, name and path is a malformed blob. An opaque instance in the
/// blob exempts it (no roles there; the guard refuses the block). Kills "skip
/// the blob cross-check".
#[test]
fn k3_a_members_opening_without_its_role_row_is_a_bad_blob() {
    let k = d(1);
    let files = blank_x(110);
    let named = NamespaceOpening { name: Some((10, 16)), ..root_x(k) };
    let (p, r) = role(&["legacy"], 0, (0, 1), Some((10, 16)));
    let cases: Vec<(&str, Vec<TInst>)> = vec![
        ("no row", vec![inst_roles(Vec::new())]),
        ("another name", vec![inst_roles(vec![role(&["legacy"], 0, (0, 1), Some((11, 17)))])]),
        ("another path", vec![inst_roles(vec![role(&["other"], 0, (0, 1), Some((10, 16)))])]),
        (
            "incomplete",
            vec![inst_roles(vec![(
                p.clone(),
                OpeningRole { complete: Some(RoleGap::Bounds), ..r },
            )])],
        ),
    ];
    for (what, insts) in cases {
        let mut store = BTreeMap::new();
        let reading = build_reading(&[], insts);
        let rows = vec![
            MembersFact { openings: vec![named.clone()], outside: Vec::new() }.into_row(),
            reading.into_row(),
        ];
        let a = put_raw(&mut store, &FactBlob::new(b"/src/x.h".to_vec(), rows));
        let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
        let err = fold(
            &shards,
            &store,
            &files,
            &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
        );
        assert!(
            matches!(&err, Err(FoldError::BadBlob { detail, .. })
                if detail.contains("has no complete role row")),
            "{what}: {err:?}"
        );
    }
    // With an opaque instance the blob is well formed and the block refuses.
    let mut store = BTreeMap::new();
    let reading = build_reading(&[], vec![inst_roles(Vec::new()), opaque_inst()]);
    let rows = vec![
        MembersFact { openings: vec![named], outside: Vec::new() }.into_row(),
        reading.into_row(),
    ];
    let a = put_raw(&mut store, &FactBlob::new(b"/src/x.h".to_vec(), rows));
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
    let out = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert_eq!(root_refusals(&out).len(), 1, "{:?}", out.notes);
    assert_eq!(counter(&out, "m4.fold.opaque_reading"), 1);
}

/// The reverse direction (WP-193 closing round, re-check l finding 4; the
/// class: a cross-check that compares in one direction only). A complete role
/// row wrote its block row, so the blob's kind 3 row has an opening with its
/// offset, name and path, or, for an outer component of a nested-name
/// definition, an opening at its offset whose path extends its own. A complete
/// row with none is a malformed blob, with or without a kind 3 row. Kills
/// mutant R2 at the fold (a whole-macro-nested row written complete) and "the
/// reverse check matches the offset only".
#[test]
fn k3_a_complete_role_row_without_its_opening_is_a_bad_blob() {
    let k = d(1);
    let files = blank_x(110);
    let named = NamespaceOpening { name: Some((10, 16)), ..root_x(k) };
    let (rp, rr) = role(&["legacy"], 0, (0, 1), Some((10, 16)));
    let own = (rp.clone(), rr.clone());
    let nested = role(&["legacy", "yaml"], 0, (0, 1), Some((20, 24)));
    let outer = (rp.clone(), OpeningRole { component: (0, 2), ..rr.clone() });
    let inner_declined = (
        vec![b"legacy".to_vec(), b"a".to_vec()],
        OpeningRole {
            component: (1, 2),
            name: Some((18, 19)),
            complete: Some(RoleGap::NameElsewhere),
            ..rr.clone()
        },
    );
    let run = |openings: Vec<NamespaceOpening>, roles: Vec<TRole>| {
        let mut store = BTreeMap::new();
        let reading = build_reading(&[], vec![inst_roles(roles)]);
        let mut rows = Vec::new();
        if !openings.is_empty() {
            rows.push(MembersFact { openings, outside: Vec::new() }.into_row());
        }
        rows.push(reading.into_row());
        let a = put_raw(&mut store, &FactBlob::new(b"/src/x.h".to_vec(), rows));
        let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![a])))] };
        fold(
            &shards,
            &store,
            &files,
            &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
        )
        .map(|_| ())
    };
    let bad = |what: &str, r: Result<(), FoldError>| {
        assert!(
            matches!(&r, Err(FoldError::BadBlob { detail, .. })
                if detail.contains("has no opening in the members row")),
            "{what}: {r:?}"
        );
    };
    // A blob with no kind 3 row and a complete role row (mutant R2's blob when
    // the nested row is the only one of its file).
    bad("no members row", run(Vec::new(), vec![nested.clone()]));
    // The root's row and its opening, plus a complete nested row at the same
    // offset with no opening of its own (R2 on `m-both`).
    bad("nested at the offset", run(vec![named.clone()], vec![own.clone(), nested.clone()]));
    // Another name, another path, another offset: each with the root's own row.
    let other_name = role(&["legacy"], 0, (0, 1), Some((11, 17)));
    bad("another name", run(vec![named.clone()], vec![own.clone(), other_name]));
    let other_path = role(&["other"], 0, (0, 1), Some((10, 16)));
    bad("another path", run(vec![named.clone()], vec![own.clone(), other_path]));
    let other_offset = role(&["legacy"], 29, (0, 1), Some((39, 45)));
    bad("another offset", run(vec![named.clone()], vec![own.clone(), other_offset]));
    // An outer component whose inner component declined and that has no opening
    // of its own (its path is not extended by any opening at the offset).
    bad("outer alone", run(Vec::new(), vec![outer.clone(), inner_declined.clone()]));
    // An outer component, its inner one declined, and at its offset only an
    // opening (with its own complete row) whose path does not extend the outer
    // row's: not accounted for (variant V6: any opening at the offset).
    let a_name = Some((18, 19));
    let other_a = NamespaceOpening {
        name: a_name,
        ..opening_at(&["other", "a"], 0, 18, 110, &[(51, 71, k)], false)
    };
    let other_a_row = role(&["other", "a"], 0, (1, 2), a_name);
    bad(
        "outer with an unrelated opening",
        run(vec![other_a], vec![outer.clone(), inner_declined.clone(), other_a_row]),
    );
    // A row that is not an outer component is accounted for by its own opening
    // only, not by one that extends its path (variant V7).
    let legacy_a = NamespaceOpening {
        name: a_name,
        ..opening_at(&["legacy", "a"], 0, 18, 110, &[(51, 71, k)], false)
    };
    let legacy_a_row = role(&["legacy", "a"], 0, (0, 1), a_name);
    bad(
        "a single row and an extending opening",
        run(vec![legacy_a], vec![own.clone(), legacy_a_row]),
    );
    // Well formed: an incomplete row needs no opening; an outer component is
    // accounted for by its own opening when the inner one declined.
    let declined = (
        nested.0.clone(),
        OpeningRole { complete: Some(RoleGap::WholeMacroNested), ..nested.1.clone() },
    );
    assert!(run(vec![named.clone()], vec![own.clone(), declined]).is_ok());
    assert!(
        run(Vec::new(), vec![(rp, OpeningRole { complete: Some(RoleGap::Bounds), ..rr })]).is_ok()
    );
    assert!(run(vec![named], vec![outer, inner_declined]).is_ok());
}

/// Completeness holds for every observer, not the first (review K finding 3,
/// mutant R4): two shards both list `y.h`; only the second lacks its reading.
#[test]
fn k2_completeness_checks_every_observer() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst(&[], &[0])]);
    let y = put_raw(
        &mut store,
        &FactBlob::new(
            b"/src/y.h".to_vec(),
            vec![build_reading(&[], vec![inst(&[], &[])]).into_row()],
        ),
    );
    let files = blank_x(110);
    let inputs = || Some(vec!["/src/x.h", "/src/y.h"]);
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(shard_with_inputs(d(0x10), vec![a, y], inputs()))),
            (d(0x20), Some(shard_with_inputs(d(0x20), vec![a], inputs()))),
        ],
    };
    let err = fold(
        &shards,
        &store,
        &files,
        &mut FoldOptions::new(rule(), src_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap_err();
    assert!(
        matches!(&err, FoldError::MissingReading { observer: Some(o), file, .. }
            if *o == d(0x20) && file == b"/src/y.h"),
        "{err}"
    );
    // Both with it: folds.
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(shard_with_inputs(d(0x10), vec![a, y], inputs()))),
            (d(0x20), Some(shard_with_inputs(d(0x20), vec![a, y], inputs()))),
        ],
    };
    assert!(
        fold(
            &shards,
            &store,
            &files,
            &mut FoldOptions::new(rule(), src_owned(), Wraps::Wired, Derived::Unwired)
        )
        .is_ok()
    );
}

/// A file the unit only probes (`__has_include`) has a `probed_only` reading:
/// no instance, so it lexes nothing and accounts for every block (review K
/// finding 4).
#[test]
fn k3_a_probed_only_reading_lexes_nothing() {
    let k = d(1);
    let mut store = BTreeMap::new();
    let a = x_reading_blob(&mut store, vec![root_x(k)], vec![inst(&[], &[0])]);
    let probed = ReadingFact { probed_only: true, ..ReadingFact::default() };
    let b = put_raw(&mut store, &FactBlob::new(b"/src/x.h".to_vec(), vec![probed.into_row()]));
    let files = blank_x(110);
    let out = fold(
        &two_observers(a, b),
        &store,
        &files,
        &mut FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired),
    )
    .unwrap();
    assert!(root_refusals(&out).is_empty(), "{:?}", out.notes);
}

// ---------------------------------------------------------------------------
// WP-252 (design 195-Ka §2.2 rule H-F, §2.3 D-skip; §11 A1): built facts.

/// One opening of `/src/x.h` at `[lo, lo + 61)`, its body `[lo + 18, lo + 60)`.
fn hf_opening(
    lo: u64,
    members: &[(u64, u64, Digest)],
    barriers: &[(u64, u64, BarrierKind)],
) -> NamespaceOpening {
    NamespaceOpening {
        open_offset: lo,
        body_lo: lo + 18,
        body_hi: lo + 60,
        close_offset: lo + 61,
        barriers: barriers.iter().map(|&(lo, hi, kind)| MemberBarrier { lo, hi, kind }).collect(),
        ..x_opening(&["legacy"], false, members)
    }
}

/// Folds `/src/x.h` read by one observer per entry of `views` (each its openings), with
/// blank pre-image bytes (`namespace legacy {` at every 100th byte), `pins` stayed.
fn hf_fold(views: &[Vec<NamespaceOpening>], pins: &[Digest], wraps: Wraps) -> FoldOutput {
    let mut store = BTreeMap::new();
    let mut items = Vec::new();
    for (i, openings) in views.iter().enumerate() {
        let b = put_blob(
            &mut store,
            &FactBlob::new(
                b"/src/x.h".to_vec(),
                vec![MembersFact { openings: openings.clone(), outside: Vec::new() }.into_row()],
            ),
        );
        let obs = d(0x10 + u8::try_from(i).unwrap());
        items.push((obs, Some(make_shard(obs, true, vec![b]))));
    }
    let mut text = Vec::new();
    for _ in 0..2 {
        let at = text.len();
        text.extend_from_slice(b"namespace legacy {");
        text.resize(at + 60, b' ');
        text.extend_from_slice(b"}");
        text.resize(at + 100, b' ');
    }
    let files: BTreeMap<Vec<u8>, Vec<u8>> = [(b"/src/x.h".to_vec(), text)].into_iter().collect();
    let mut opts = FoldOptions::new(rule(), no_owned(), wraps, Derived::Unwired);
    opts.pins = pins.to_vec();
    fold(&VecShards { items }, &store, &files, &mut opts).unwrap()
}

type HfRefusal = (u64, u64, BlockRefusalKind, Vec<Digest>);
type HfBlock = (BlockDisposition, Vec<(u64, u64)>, Vec<HfRefusal>);

fn hf_blocks(out: &FoldOutput) -> Vec<HfBlock> {
    let fp = out.file_parts.get(b"/src/x.h".as_slice()).unwrap();
    fp.blocks
        .iter()
        .map(|b| {
            (
                b.disposition,
                b.runs.iter().map(|r| (r.lo, r.hi)).collect(),
                b.refusals.iter().map(|r| (r.lo, r.hi, r.kind, r.pins.clone())).collect(),
            )
        })
        .collect()
}

/// H-F under `Wired`: a run covers the stayer, so nothing is refused; under `Unwired`
/// (production) no stayer is covered and the `Mixed` root refuses `stay_not_honoured`
/// at its extent, pinning its movers, with no run. The counters say so. Kills "rule
/// off" and, with `migrate_survey`, "a production call site passes `Wired`".
#[test]
fn h_f_wired_run_covers_no_refusal() {
    let (k_s, k_m) = (d(1), d(2));
    let views = [vec![hf_opening(0, &[(19, 30, k_s), (31, 50, k_m)], &[])]];
    let out = hf_fold(&views, &[k_s], Wraps::Wired);
    assert_eq!(hf_blocks(&out), [(BlockDisposition::Mixed, vec![(19, 30)], vec![])]);
    assert_eq!(counter(&out, "m4.fold.stay_not_honoured"), 0);
    assert_eq!(counter(&out, "m4.fold.mixed_roots"), 1);
    let out = hf_fold(&views, &[k_s], Wraps::Unwired);
    let snh = BlockRefusalKind::StayNotHonoured;
    assert_eq!(hf_blocks(&out), [(BlockDisposition::Mixed, vec![], vec![(0, 61, snh, vec![k_m])])]);
    assert_eq!(counter(&out, "m4.fold.stay_not_honoured"), 1);
    assert_eq!(counter(&out, "m4.fold.mixed_roots"), 1);
    // No stayer: `AllMovers`, nothing refused, nothing counted.
    let out = hf_fold(&views, &[], Wraps::Unwired);
    assert_eq!(hf_blocks(&out), [(BlockDisposition::AllMovers, vec![], vec![])]);
    assert_eq!(counter(&out, "m4.fold.stay_not_honoured"), 0);
    assert_eq!(counter(&out, "m4.fold.mixed_roots"), 0);
}

/// H-F under `Wired`: one stayer lies in a refused member span (`macro_body`), so no run
/// covers it and the root refuses beside that refusal, pinning every mover; the other
/// stayer, which a run would cover, gets none: a refused root has no runs. Kills "runs
/// kept for a refused root".
#[test]
fn h_f_refused_root_has_no_runs() {
    let (k_stay_a, k_move_a, k_stay_b, k_move_b) = (d(1), d(2), d(3), d(4));
    let views = [vec![hf_opening(
        0,
        &[(19, 30, k_stay_a), (19, 30, k_move_a), (35, 40, k_stay_b), (45, 50, k_move_b)],
        &[(19, 30, BarrierKind::MacroExpansion)],
    )]];
    let out = hf_fold(&views, &[k_stay_a, k_stay_b], Wraps::Wired);
    let snh = BlockRefusalKind::StayNotHonoured;
    assert_eq!(
        hf_blocks(&out),
        [(
            BlockDisposition::Mixed,
            vec![],
            vec![
                (0, 61, snh, vec![k_move_a, k_move_b]),
                (19, 30, BlockRefusalKind::MacroBody, vec![k_move_a])
            ],
        )]
    );
    assert_eq!(counter(&out, "m4.fold.stay_not_honoured"), 1);
    // The cure: staying the pins keeps the root, with no refusal.
    let out = hf_fold(&views, &[k_stay_a, k_stay_b, k_move_a, k_move_b], Wraps::Wired);
    assert_eq!(hf_blocks(&out), [(BlockDisposition::AllStayers, vec![], vec![])]);
}

/// H-F under `Wired`, a nested opening: the root's only direct member moves, and the
/// nested opening (macro-written braces, so refused `macro_body` at the root) holds a
/// stayer and a mover. The stayer's block is refused, so it is not covered: the root
/// refuses `stay_not_honoured` pinning its SUBTREE movers (the nested one too), and no
/// block of the subtree has runs. Kills "pins = the root's direct movers".
#[test]
fn h_f_wired_uncovered_stayer_refuses() {
    let (k_m, k_s, k_m2) = (d(1), d(2), d(3));
    let root = NamespaceOpening {
        close_offset: 161,
        body_hi: 160,
        ..hf_opening(0, &[(19, 30, k_m)], &[])
    };
    let nested = NamespaceOpening {
        macro_placements: Vec::new(),
        namespace_path: vec![b"legacy".to_vec(), b"sub".to_vec()],
        open_offset: 40,
        body_lo: 40,
        body_hi: 120,
        close_offset: 121,
        ..hf_opening(40, &[(60, 70, k_s), (80, 90, k_m2)], &[])
    };
    let out = hf_fold(&[vec![root, nested]], &[k_s], Wraps::Wired);
    let snh = BlockRefusalKind::StayNotHonoured;
    let blocks = hf_blocks(&out);
    assert_eq!(blocks.len(), 2, "{blocks:?}");
    assert!(blocks.iter().all(|(_, runs, _)| runs.is_empty()), "{blocks:?}");
    assert!(blocks[0].2.contains(&(0, 161, snh, vec![k_m, k_m2])), "{blocks:?}");
    assert!(blocks[1].2.is_empty(), "{blocks:?}");
}

/// `covered` reads a run of the stayer's own opening. `k_s` is declared in two roots: in
/// the first a run covers it; in the second one text holds it and a mover (`include_split`
/// at that span), so no run of the second covers it and the second refuses
/// `stay_not_honoured` while the first does not. Kills "`covered` accepts a run of
/// another opening".
#[test]
fn h_f_covered_is_a_run_of_the_same_opening() {
    let (k_s, k_a, k_b) = (d(1), d(2), d(3));
    let views = [vec![
        hf_opening(0, &[(19, 30, k_s), (31, 50, k_a)], &[]),
        hf_opening(100, &[(119, 130, k_s), (119, 130, k_b)], &[]),
    ]];
    let out = hf_fold(&views, &[k_s], Wraps::Wired);
    let snh = BlockRefusalKind::StayNotHonoured;
    assert_eq!(
        hf_blocks(&out),
        [
            (BlockDisposition::Mixed, vec![(19, 30)], vec![]),
            (
                BlockDisposition::Mixed,
                vec![],
                vec![
                    (100, 161, snh, vec![k_b]),
                    (119, 130, BlockRefusalKind::IncludeSplit, vec![k_b]),
                ],
            ),
        ]
    );
    assert_eq!(counter(&out, "m4.fold.stay_not_honoured"), 1);
    assert_eq!(counter(&out, "m4.fold.mixed_roots"), 2);
}

/// H-F's pins are the root's subtree movers merged over every observer: one observer
/// reads a mover (`k_ma`) the other does not, and the refusal pins it too, so one round
/// cures. Kills "pins from one view".
#[test]
fn h_f_pins_merge_every_observer() {
    let (k_s, k_m, k_ma) = (d(1), d(2), d(3));
    let views = [
        vec![hf_opening(0, &[(19, 30, k_s), (31, 40, k_m)], &[])],
        vec![hf_opening(0, &[(19, 30, k_s), (31, 40, k_m), (41, 50, k_ma)], &[])],
    ];
    for order in [[0, 1], [1, 0]] {
        let v = [views[order[0]].clone(), views[order[1]].clone()];
        let out = hf_fold(&v, &[k_s], Wraps::Unwired);
        let snh = BlockRefusalKind::StayNotHonoured;
        assert_eq!(
            hf_blocks(&out),
            [(BlockDisposition::Mixed, vec![], vec![(0, 61, snh, vec![k_m, k_ma])])]
        );
        let out = hf_fold(&v, &[k_s, k_m, k_ma], Wraps::Unwired);
        assert_eq!(hf_blocks(&out), [(BlockDisposition::AllStayers, vec![], vec![])]);
    }
}

/// D-skip (§2.3) on built facts: a skipped group decides no disposition. Every parsed
/// member staying keeps the block (`AllStayers`), any parsed mover with a stayer is
/// `Mixed` (and refuses under `Unwired`), and movers alone are `AllMovers`. Kills "D-skip
/// reverted" (the first would be `Mixed`) and "D-skip applied with a parsed mover" (the
/// second would be `AllStayers`).
#[test]
fn d_skip_built_facts() {
    let (k_s, k_m) = (d(1), d(2));
    let skipped = |members: &[(u64, u64, Digest)]| NamespaceOpening {
        has_skipped_group: true,
        ..hf_opening(0, members, &[(31, 50, BarrierKind::SkippedGroup)])
    };
    let snh = BlockRefusalKind::StayNotHonoured;
    let out = hf_fold(&[vec![skipped(&[(19, 30, k_s)])]], &[k_s], Wraps::Unwired);
    assert_eq!(hf_blocks(&out), [(BlockDisposition::AllStayers, vec![], vec![])]);
    assert_eq!(counter(&out, "m4.fold.mixed_roots"), 0);
    // Under `Wired` too: reverted, the block would be `Mixed` with its stayer's run
    // (covered, so no H-F refusal) and renamed. (Under `Unwired`, H-F's empty-pin
    // answer would mask the revert: a `Mixed` root with no mover is kept.)
    let out = hf_fold(&[vec![skipped(&[(19, 30, k_s)])]], &[k_s], Wraps::Wired);
    assert_eq!(hf_blocks(&out), [(BlockDisposition::AllStayers, vec![], vec![])]);
    assert_eq!(counter(&out, "m4.fold.mixed_roots"), 0);
    let out = hf_fold(&[vec![skipped(&[(19, 30, k_s), (51, 55, k_m)])]], &[k_s], Wraps::Unwired);
    assert_eq!(hf_blocks(&out), [(BlockDisposition::Mixed, vec![], vec![(0, 61, snh, vec![k_m])])]);
    let out = hf_fold(&[vec![skipped(&[(19, 30, k_s), (51, 55, k_m)])]], &[k_s], Wraps::Wired);
    assert_eq!(hf_blocks(&out), [(BlockDisposition::Mixed, vec![(19, 30)], vec![])]);
    let out = hf_fold(&[vec![skipped(&[(51, 55, k_m)])]], &[], Wraps::Unwired);
    assert_eq!(hf_blocks(&out), [(BlockDisposition::AllMovers, vec![], vec![])]);
}

// ---------------------------------------------------------------------------
// WP-254 (195-Ka A3, OWN-G): unlisted declaring files, longest-match lists, S1g

fn own_g_counter(out: &FoldOutput, name: &str) -> Option<u64> {
    out.counters.iter().find(|c| c.name == name).map(|c| c.value)
}

fn own_g_reasons<'a>(out: &'a FoldOutput, key: &Digest) -> Option<&'a [StayReason]> {
    out.stay_set.entries.iter().find(|e| e.key == *key).map(|e| e.reasons.as_slice())
}

#[test]
fn own_g_fold_unlisted_declaring_file_error_and_unlisted_readonly() {
    let (k1, k2) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let b1 = put_raw(
        &mut store,
        &FactBlob::new(
            b"/build/gen_a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![owned(k1, KeyKind::Variable, "legacy::GenA", true)],
                    local: Vec::new(),
                }
                .into_row(),
            ],
        ),
    );
    let b2 = put_raw(
        &mut store,
        &FactBlob::new(
            b"/other/gen_b.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![owned(k2, KeyKind::Variable, "legacy::GenB", true)],
                    local: Vec::new(),
                }
                .into_row(),
            ],
        ),
    );
    let shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1, b2])))] };
    let ownership = slip_model::transform::Ownership {
        owned: vec![b"/src".to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };

    // Default (unlisted_readonly == false): input error naming both unlisted declaring files in sorted order.
    let mut opts = FoldOptions::new(rule(), ownership.clone(), Wraps::Unwired, Derived::Unwired);
    let err = fold(&shards, &store, &NoFiles, &mut opts).unwrap_err();
    assert!(
        matches!(&err, FoldError::UnlistedDeclaringFiles { files }
            if files == &vec![b"/build/gen_a.h".to_vec(), b"/other/gen_b.h".to_vec()]),
        "{err}"
    );
    assert!(err.to_string().contains("/build/gen_a.h"), "{err}");
    assert!(err.to_string().contains("/other/gen_b.h"), "{err}");
    assert!(err.to_string().contains("--unlisted-readonly"), "{err}");

    // `--unlisted-readonly` restores the old default and records the files in `unlisted_root_files`.
    let mut opts_ro = FoldOptions::new(rule(), ownership, Wraps::Unwired, Derived::Unwired);
    opts_ro.unlisted_readonly = true;
    let out = fold(&shards, &store, &NoFiles, &mut opts_ro).unwrap();
    assert_eq!(
        out.unlisted_root_files,
        vec![b"/build/gen_a.h".to_vec(), b"/other/gen_b.h".to_vec()]
    );
    assert_eq!(own_g_counter(&out, "m4.fold.unlisted_root_files"), Some(2));
    assert_eq!(own_g_reasons(&out, &k1), Some(&[StayReason::S1Dependency][..]));
    assert_eq!(own_g_reasons(&out, &k2), Some(&[StayReason::S1Dependency][..]));

    // Listing them in `--readonly` succeeds with `unlisted_root_files` empty and S1 stay reasons.
    let listed_ro = slip_model::transform::Ownership {
        owned: vec![b"/src".to_vec()],
        readonly: vec![b"/build".to_vec(), b"/other".to_vec()],
        rebuilt: Vec::new(),
    };
    let mut opts_listed = FoldOptions::new(rule(), listed_ro, Wraps::Unwired, Derived::Unwired);
    let out_listed = fold(&shards, &store, &NoFiles, &mut opts_listed).unwrap();
    assert!(out_listed.unlisted_root_files.is_empty());
    assert_eq!(own_g_counter(&out_listed, "m4.fold.unlisted_root_files"), Some(0));
    assert_eq!(own_g_reasons(&out_listed, &k1), Some(&[StayReason::S1Dependency][..]));
}

#[test]
fn own_g_fold_s1g_derived_unwired_vs_wired_and_policy_moves() {
    let (k_gen, k_local) = (d(1), d(2));
    let mut store = BTreeMap::new();
    let b = put_raw(
        &mut store,
        &FactBlob::new(
            b"/build/abi-breaking.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![OwnershipEntry {
                        key: k_gen,
                        kind: KeyKind::Variable,
                        dependency: false,
                        rebuilt_opening: true,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::DisableABIBreakingChecks".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                    local: vec![OwnershipEntry {
                        key: k_local,
                        kind: KeyKind::Variable,
                        dependency: false,
                        rebuilt_opening: true,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::LocalABI".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b])))] };
    let ownership = slip_model::transform::Ownership {
        owned: vec![b"/src".to_vec()],
        readonly: Vec::new(),
        rebuilt: vec![b"/build".to_vec()],
    };

    // Derived::Unwired: S1g stay reason (NOT S1), exported in kept/local_kept, passes WA3,
    // and `policy moves` cannot override S1g.
    let mut opts = FoldOptions::new(rule(), ownership.clone(), Wraps::Unwired, Derived::Unwired);
    opts.policy = Policy::parse("moves legacy::DisableABIBreakingChecks\n").unwrap();
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert_eq!(own_g_reasons(&out, &k_gen), Some(&[StayReason::S1gGenerated][..]));
    let lk = local_unit_key(&k_local, b"/build/abi-breaking.h");
    assert_eq!(own_g_reasons(&out, &lk), Some(&[StayReason::S1gGenerated][..]));
    assert!(out.stay_set.kept.contains(&k_gen), "S1g must be exported to kept for slip verify");
    assert!(
        out.stay_set
            .local_kept
            .iter()
            .any(|l| l.key == k_local && l.file == b"/build/abi-breaking.h"),
        "TU-local S1g must be exported to local_kept"
    );
    assert_eq!(own_g_counter(&out, "m4.fold.generated_held"), Some(2));
    assert!(out.unlisted_root_files.is_empty());

    // Derived::Wired: S1g is NOT applied (unit is not held by S1g, so without a MembersFact
    // row WA3 fails closed with `unit_unknown` — proving Wired does not silently hold it).
    let mut opts_wired = FoldOptions::new(rule(), ownership, Wraps::Unwired, Derived::Wired);
    let err = fold(&shards, &store, &NoFiles, &mut opts_wired).unwrap_err();
    assert!(
        matches!(err, FoldError::MoverUnknown { .. }) && err.to_string().contains("unit_unknown"),
        "expected MoverUnknown (unit_unknown) under Wired, got {err}"
    );
}

#[test]
fn own_g_fold_longest_match_precedence_all_permutations() {
    use slip_model::transform::{FileClass, Ownership};
    let o = Ownership {
        owned: vec![b"/a".to_vec(), b"/a/gen/hand".to_vec()],
        readonly: vec![
            b"/a/gen/vendor".to_vec(),
            b"/build/_deps".to_vec(),
            b"/build/one.h".to_vec(),
        ],
        rebuilt: vec![b"/a/gen".to_vec(), b"/build".to_vec()],
    };
    assert_eq!(o.class(b"/a/src.cpp"), FileClass::Owned);
    assert!(o.is_listed(b"/a/src.cpp"));
    assert_eq!(o.class(b"/a/gen/foo.h"), FileClass::Rebuilt);
    assert!(o.is_listed(b"/a/gen/foo.h"));
    assert_eq!(o.class(b"/a/gen/vendor/dep.h"), FileClass::ReadOnly);
    assert!(o.is_listed(b"/a/gen/vendor/dep.h"));
    assert_eq!(o.class(b"/a/gen/hand/mine.h"), FileClass::Owned);
    assert!(o.is_listed(b"/a/gen/hand/mine.h"));
    assert_eq!(o.class(b"/build/abi-breaking.h"), FileClass::Rebuilt);
    assert!(o.is_listed(b"/build/abi-breaking.h"));
    assert_eq!(o.class(b"/build/_deps/third.h"), FileClass::ReadOnly);
    assert!(o.is_listed(b"/build/_deps/third.h"));
    assert_eq!(o.class(b"/build/one.h"), FileClass::ReadOnly);
    assert!(o.is_listed(b"/build/one.h"));
    // Non-prefix sibling `build2` is NOT covered by `/build` and is UNLISTED.
    assert_eq!(o.class(b"/build2/gen.h"), FileClass::ReadOnly);
    assert!(!o.is_listed(b"/build2/gen.h"));
}

// ---------------------------------------------------------------------------
// Policy directive `only` (`spec/migrate.md` §4.2, §4.3, §7)

/// One owned ownership entry of the `only` tests (no designator: name targets bind by
/// label).
fn only_entry(key: Digest, kind: KeyKind, name: &str, ns: &[&str]) -> OwnershipEntry {
    OwnershipEntry {
        key,
        kind,
        dependency: false,
        rebuilt_opening: false,
        is_unit: true,
        unit: None,
        designator: None,
        designator_known: true,
        name: name.to_owned(),
        namespace_path: ns.iter().map(|s| s.as_bytes().to_vec()).collect(),
    }
}

/// The `only` tests' facts, one file `/src/a.h`: `legacy::sys::A`, `legacy::sys::B`
/// (a nested namespace), `legacy::sys::v2::C` (an inline namespace inside it, as the
/// extract writes its path), `legacy::Top`, a member `legacy::sys::A::m` that is no unit
/// of its own (its unit is `A`), and two TU-local units, `legacy::(anonymous)::h` and
/// `legacy::sys::(anonymous)::g`.
struct OnlyFacts {
    store: BTreeMap<Digest, Vec<u8>>,
    shards: VecShards,
    a: Digest,
    b: Digest,
    c: Digest,
    top: Digest,
    member: Digest,
    h: Digest,
    g: Digest,
}

fn only_facts() -> OnlyFacts {
    const FILE: &[u8] = b"/src/a.h";
    let (a, b, c, top, member, h_raw, g_raw) = (d(1), d(2), d(3), d(4), d(5), d(6), d(7));
    let (h_key, g_key) = (local_unit_key(&h_raw, FILE), local_unit_key(&g_raw, FILE));
    let mut store = BTreeMap::new();
    let mut mem = only_entry(member, KeyKind::Function, "legacy::sys::A::m", &["legacy", "sys"]);
    mem.is_unit = false;
    mem.unit = Some(a);
    let blob = put_blob(
        &mut store,
        &FactBlob::new(
            FILE.to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        only_entry(a, KeyKind::Class, "legacy::sys::A", &["legacy", "sys"]),
                        only_entry(b, KeyKind::Class, "legacy::sys::B", &["legacy", "sys"]),
                        only_entry(c, KeyKind::Class, "legacy::sys::C", &["legacy", "sys", "v2"]),
                        only_entry(top, KeyKind::Class, "legacy::Top", &["legacy"]),
                        mem,
                    ],
                    local: vec![
                        only_entry(
                            h_raw,
                            KeyKind::Function,
                            "legacy::(anonymous namespace)::h",
                            &["legacy", "(anonymous)"],
                        ),
                        only_entry(
                            g_raw,
                            KeyKind::Function,
                            "legacy::sys::(anonymous namespace)::g",
                            &["legacy", "sys", "(anonymous)"],
                        ),
                    ],
                }
                .into_row(),
                members_row(&[a, b, c, top, h_key, g_key]),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob])))] };
    OnlyFacts { store, shards, a, b, c, top, member, h: h_key, g: g_key }
}

fn fold_only(f: &OnlyFacts, policy: &str) -> Result<FoldOutput, FoldError> {
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse(policy).unwrap();
    fold(&f.shards, &f.store, &NoFiles, &mut opts)
}

fn why_arm(out: &FoldOutput, key: Digest) -> Option<&str> {
    out.stay_why.iter().find(|w| w.key == key).map(|w| w.arm.as_str())
}

fn only_counter(out: &FoldOutput, name: &str) -> Option<u64> {
    out.counters.iter().find(|c| c.name == name).map(|c| c.value)
}

/// §4.2, §4.3 (`only`, arm `outside_only`): `only legacy::sys::*` binds every unit whose
/// namespace path starts with `legacy::sys`, an inline namespace inside it and a TU-local
/// unit of an unnamed namespace inside it included; every other owned unit under `--from`,
/// a TU-local one included, stays by S3 with the arm `outside_only`; `stay` wins over
/// `only`, with the arm `policy`, and its unit has a line in the notes; a member that is no
/// unit of its own is never seeded (it follows its unit).
#[test]
fn only_wildcard_seeds_outside_only_and_stay_wins() {
    let f = only_facts();
    let out = fold_only(&f, "only legacy::sys::*\nstay legacy::sys::B\n").unwrap();
    for moving in [f.a, f.c, f.g, f.member] {
        assert!(!out.stay_set.contains(&moving), "{moving} moves");
    }
    for staying in [f.b, f.top, f.h] {
        assert_eq!(out.stay_set.get(&staying), Some(&[StayReason::S3Policy][..]), "{staying}");
    }
    assert_eq!(why_arm(&out, f.b), Some("policy"));
    assert_eq!(why_arm(&out, f.top), Some("outside_only"));
    assert_eq!(why_arm(&out, f.h), Some("outside_only"));
    assert_eq!(only_counter(&out, "m4.fold.outside_only"), Some(2));
    let only_binding: Vec<&PolicyBinding> =
        out.bindings.iter().filter(|b| b.entry.kind == PolicyKind::Only).collect();
    assert_eq!(only_binding.len(), 1);
    assert_eq!(only_binding[0].form, PolicyTargetForm::Wildcard);
    let mut bound = vec![f.a, f.b, f.c, f.g];
    bound.sort();
    assert_eq!(only_binding[0].units, bound);
    let lines: Vec<&String> =
        out.notes.iter().filter(|n| n.starts_with("policy: only legacy::sys::*: ")).collect();
    assert_eq!(lines.len(), 1, "{:?}", out.notes);
    assert!(
        lines[0].starts_with("policy: only legacy::sys::*: legacy::sys::B (@")
            && lines[0].ends_with(") stays (S3Policy; arm policy)"),
        "{}",
        lines[0]
    );

    // A `stay` entry outside the allow-list: the unit is both kept by `stay` and outside
    // `only`; `stay` wins, so its arm is `policy`, and it is still counted as seeded.
    let out = fold_only(&f, "only legacy::sys::*\nstay legacy::Top\n").unwrap();
    assert_eq!(out.stay_set.get(&f.top), Some(&[StayReason::S3Policy][..]));
    assert_eq!(why_arm(&out, f.top), Some("policy"));
    assert_eq!(why_arm(&out, f.h), Some("outside_only"));
    assert_eq!(only_counter(&out, "m4.fold.outside_only"), Some(2));
    assert!(out.notes.iter().all(|n| !n.starts_with("policy: only ")), "{:?}", out.notes);
}

/// §4.3: an `only` unit can still end as a stayer; S7 keeps a specialisation the allow-list
/// names when its primary stays, and the notes say by which rule and arm.
#[test]
fn only_unit_kept_by_s7_is_reported() {
    let mut store = BTreeMap::new();
    let (k_prim, k_spec, k_free) = (d(10), d(20), d(30));
    let blob = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        only_entry(k_prim, KeyKind::ClassTemplate, "legacy::T", &["legacy"]),
                        only_entry(k_spec, KeyKind::Specialisation, "legacy::T<int>", &["legacy"]),
                        only_entry(k_free, KeyKind::Function, "legacy::free()", &["legacy"]),
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[k_prim, k_spec, k_free]),
                PrimariesFact { links: vec![PrimaryLink { dependent: k_spec, primary: k_prim }] }
                    .into_row(),
            ],
        ),
    );
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse("only legacy::T<int>\nonly legacy::free()\n").unwrap();
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert_eq!(out.stay_set.get(&k_prim), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.stay_set.get(&k_spec), Some(&[StayReason::S7Primary][..]));
    assert!(!out.stay_set.contains(&k_free));
    assert_eq!(only_counter(&out, "m4.fold.outside_only"), Some(1));
    let lines: Vec<&String> = out.notes.iter().filter(|n| n.starts_with("policy: only ")).collect();
    assert_eq!(lines.len(), 1, "{:?}", out.notes);
    assert!(
        lines[0].starts_with("policy: only legacy::T<int>: legacy::T<int> (@")
            && lines[0].ends_with(") stays (S7Primary; arm primary_to_dependent)"),
        "{}",
        lines[0]
    );
}

/// §4.2 and `09` §3.1: an `only` entry that binds nothing is `PolicyNamesNothing`, by
/// wildcard, name and unit id; the wildcard path is the namespace path as written, so an
/// inline segment is not elided (`only legacy::v2::*` names nothing here, and
/// `legacy::sys::v2::*` binds `C` alone).
#[test]
fn only_naming_nothing_fails_and_wildcard_keeps_inline_segments() {
    let f = only_facts();
    for (policy, msg) in [
        ("only legacy::nothing::*\n", "policy: only legacy::nothing::* names no entity"),
        ("only legacy::v2::*\n", "policy: only legacy::v2::* names no entity"),
        (
            "only legacy::does_not_exist()\n",
            "policy: only legacy::does_not_exist() names no entity",
        ),
        ("only @0000000000000000\n", "policy: only @0000000000000000 names no entity"),
    ] {
        let err = fold_only(&f, policy).unwrap_err();
        assert!(matches!(err, FoldError::PolicyNamesNothing { .. }), "{policy}: {err}");
        assert_eq!(err.to_string(), msg);
    }
    let out = fold_only(&f, "only legacy::sys::v2::*\n").unwrap();
    assert!(!out.stay_set.contains(&f.c));
    for staying in [f.a, f.b, f.top, f.h, f.g] {
        assert!(out.stay_set.contains(&staying), "{staying}");
    }
}

/// §4.2: `only` takes the target forms of `stay`; a unit-id target binds its unit, and
/// `only <from>::*` binds every unit, so it seeds nothing and the stay set is the one
/// without a policy (the basis differs only by the policy it records).
#[test]
fn only_key_target_and_whole_root_is_the_identity_on_the_stay_set() {
    let f = only_facts();
    let out = fold_only(&f, &format!("only @{}\n", f.top)).unwrap();
    assert!(!out.stay_set.contains(&f.top));
    for staying in [f.a, f.b, f.c, f.h, f.g] {
        assert!(out.stay_set.contains(&staying), "{staying}");
    }
    let none = fold_only(&f, "").unwrap();
    let all = fold_only(&f, "only legacy::*\n").unwrap();
    assert_eq!(all.stay_set, none.stay_set);
    assert_eq!(all.basis.stay_set, none.basis.stay_set);
    assert_eq!(only_counter(&all, "m4.fold.outside_only"), Some(0));
    assert_eq!(only_counter(&none, "m4.fold.outside_only"), None);
    assert_ne!(all.root_digest, none.root_digest);
}

/// §4.2, §7 (WP-396): a policy without `only` folds to a byte-identical basis. The root
/// digests below were computed by this test's folds on the commit before `only` existed;
/// a change to the policy encoding, resolution or the stay set of a policy without `only`
/// changes one of them.
#[test]
fn policy_without_only_basis_digests_are_unchanged() {
    let f = only_facts();
    let cases: [(&str, &str); 6] = [
        ("", "1bae2775f1375829e00539ddcb04d1a238f4d30a1ad2cd09ed98d05c99b8a000"),
        (
            "stay legacy::sys::B\n",
            "747dcdb7ecb2230c596a40114433b21095f4a550d34f5d7c45114fc248dfc019",
        ),
        (
            "stay legacy::sys::*\n",
            "9ad39a3f31533efc1c7f08d2535bdae23028d6de9d21084e3f92d107c69a3738",
        ),
        ("moves legacy::Top\n", "7fe07a5e2a4ec679f92dff853469334a33c1830e02ce6a0d66b2e8893c0c4b1c"),
        ("adl-hook swap\n", "3c9f6eb26218540246010fb77f0c0188464b87518f4834df0cf5b83e58b379c3"),
        (
            "stay legacy::Top\nstay legacy::sys::v2::*\nadl-hook swap\n",
            "8c96309d61469163dd90c98ed4b5fe07616144bd7b8edccfd318dc88bbdce623",
        ),
    ];
    for (policy, want) in cases {
        let out = fold_only(&f, policy).unwrap();
        assert_eq!(only_counter(&out, "m4.fold.outside_only"), None, "{policy}");
        assert_eq!(out.root_digest.to_string(), want, "{policy:?}");
    }
}

/// §4.3 (`only`, arm `outside_only`): the seed covers OWNED units only ("every owned unit
/// under `--from`, ... with `ever_owned` and `ever_unit`"). A unit under `--from` that every
/// observer reads as a dependency (a read-only file) stays by S1 alone: the allow-list never
/// seeds it, and `m4.fold.outside_only` does not count it.
#[test]
fn only_outside_seed_skips_dependency_units() {
    let (a, top, dep) = (d(1), d(2), d(3));
    let mut store = BTreeMap::new();
    let owned = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        only_entry(a, KeyKind::Class, "legacy::sys::A", &["legacy", "sys"]),
                        only_entry(top, KeyKind::Class, "legacy::Top", &["legacy"]),
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[a, top]),
            ],
        ),
    );
    let mut dep_entry = only_entry(dep, KeyKind::Class, "legacy::Dep", &["legacy"]);
    dep_entry.dependency = true;
    let ro = put_blob(
        &mut store,
        &FactBlob::new(
            b"/ro/dep.h".to_vec(),
            vec![OwnershipFact { entities: vec![dep_entry], local: Vec::new() }.into_row()],
        ),
    );
    let shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![owned, ro])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse("only legacy::sys::*\n").unwrap();
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert!(!out.stay_set.contains(&a), "legacy::sys::A moves");
    assert_eq!(out.stay_set.get(&top), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.stay_set.get(&dep), Some(&[StayReason::S1Dependency][..]));
    assert_eq!(only_counter(&out, "m4.fold.outside_only"), Some(1));
}

/// WP-407 (review round 1): two keyless (`pinned`) functions in one file lose their
/// reach, `g(B)` (row at 5) and `h(B, C)` (row at 81). Every keyless function is the
/// same `UnitRef::Pinned`, so the report keys a keyless entry by its row's site: three
/// entries, not two.
#[test]
fn wp407_two_keyless_functions_each_listed() {
    let (k_b, k_c) = (d(1), d(2));
    let ents = [(k_b, "legacy::B"), (k_c, "legacy::C")];
    let row = |site: u64, bringers: Vec<UnitRef>| HoldRow {
        class: HoldClass::HReach,
        site,
        holder: None,
        routes: vec![adl_route(UnitRef::Pinned, bringers)],
    };
    let out = fold_holds(
        b"/src/f.h",
        &ents,
        vec![],
        vec![
            row(5, vec![UnitRef::Keyed(k_b)]),
            row(81, vec![UnitRef::Keyed(k_b), UnitRef::Keyed(k_c)]),
        ],
        "",
    );
    let lost: Vec<_> = out.adl_reach_lost.iter().map(|r| (r.function, r.from, r.site)).collect();
    assert_eq!(
        lost,
        vec![(UnitRef::Pinned, k_b, 5), (UnitRef::Pinned, k_b, 81), (UnitRef::Pinned, k_c, 81)]
    );
}

#[test]
fn wp466_only_physical_links_close_the_hand_listed_seed_set() {
    let file = b"/src/physical.cpp";
    let keys: Vec<_> = (1..=10).map(d).collect();
    let entities = keys
        .iter()
        .enumerate()
        .map(|(i, &key)| owned(key, KeyKind::Class, &format!("legacy::T{}", i + 1), false))
        .collect();
    let friend = PrimaryLink { dependent: d(2), primary: d(1) };
    let links = vec![
        friend,
        PrimaryLink { dependent: d(3), primary: d(2) },
        PrimaryLink { dependent: d(5), primary: d(4) },
    ];
    let ordinary = LookupHoldsFact {
        rows: vec![HoldRow {
            class: HoldClass::HDep,
            site: 72,
            holder: Some(UnitRef::Keyed(d(6))),
            routes: vec![ord_ns_route(UnitRef::Keyed(d(2)))],
        }],
    };
    let adl = |class, site, found, bringer| HoldRow {
        class,
        site,
        holder: None,
        routes: vec![adl_route(UnitRef::Keyed(d(found)), vec![UnitRef::Keyed(d(bringer))])],
    };
    let mut rows = vec![
        OwnershipFact { entities, local: vec![] }.into_row(),
        members_row(&keys),
        PrimariesFact { links }.into_row(),
        PrimariesFact { links: vec![friend] }.into_physical_friends_row(),
        ordinary.into_ordinary_lookup_row(),
        holds_row(vec![
            adl(HoldClass::HOp, 42, 4, 1),
            adl(HoldClass::HReach, 43, 7, 1),
            adl(HoldClass::HReach, 44, 1, 8),
            adl(HoldClass::HNamed, 45, 9, 4),
        ]),
    ];
    rows.sort_by_key(|row| row.kind);
    let mut store = BTreeMap::new();
    let b = put_blob(&mut store, &FactBlob::new(file.to_vec(), rows));
    let shards = VecShards { items: vec![(d(20), Some(make_shard(d(20), true, vec![b])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse("stay legacy::T1\n").unwrap();
    opts.pins = vec![d(10)];
    opts.physical_only = true;
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert_eq!(out.stayer_units, vec![d(1), d(2), d(3)]);
    assert_eq!(out.mover_units, keys[3..]);
    assert_eq!(out.adl_reach_lost.len(), 2);
    let physical = out.physical.unwrap();
    let stays = |k: &Digest| out.stay_set.contains(k);
    assert_eq!(physical.co_location(file, 42, 43, &stays), Some(vec![d(4)]));
    assert_eq!(physical.close([d(4)]), BTreeSet::from([d(4), d(5)]));
    assert_eq!(physical.co_location(file, 72, 73, &stays), Some(vec![d(6)]));
    assert_eq!(physical.co_location(file, 43, 45, &stays), None);
    assert_eq!(physical.co_location(file, 45, 46, &stays), None);
    assert_eq!(physical.co_location(b"/other.cpp", 42, 43, &stays), None);
    opts.physical_only = false;
    let default = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert!(
        default.stayer_units.contains(&d(4))
            && default.stayer_units.contains(&d(6))
            && default.stayer_units.contains(&d(10))
    );
}

#[test]
fn wp466_macro_root_holds_its_nested_text_but_not_other_openings() {
    let mut store = BTreeMap::new();
    let mut blobs = Vec::new();
    for (index, spelled) in [(1, false), (2, true)] {
        let root = named(x_opening(&["legacy"], false, &[]));
        let inner = NamespaceOpening {
            open_offset: 19,
            body_lo: 32,
            body_hi: 48,
            close_offset: 49,
            name: Some((29, 30)),
            ..x_opening(&["legacy", "N"], false, &[(34, 46, d(index))])
        };
        let mut role = role_of(&root);
        role.1.spelled = spelled;
        let reading = build_reading(
            &[],
            vec![TInst { opaque: false, skipped: vec![], roles: vec![role, role_of(&inner)] }],
        );
        let rows = vec![
            OwnershipFact {
                entities: vec![owned(
                    d(index),
                    KeyKind::Class,
                    &format!("legacy::N::C{index}"),
                    false,
                )],
                local: vec![],
            }
            .into_row(),
            MembersFact { openings: vec![root, inner], outside: vec![] }.into_row(),
            reading.into_row(),
        ];
        blobs.push(put_blob(
            &mut store,
            &FactBlob::new(format!("/src/{index}.cpp").into_bytes(), rows),
        ));
    }
    let shards = VecShards { items: vec![(d(20), Some(make_shard(d(20), true, blobs)))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.physical_only = true;
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert_eq!(out.stayer_units, vec![d(1)]);
    assert_eq!(out.mover_units, vec![d(2)]);
    assert_eq!(out.stay_why[0].arm, "unwritable_opening");
}

/// An observation of the same member under another unit must erase the
/// unique owner, even if both units move. Repeated agreement is harmless.
#[test]
fn wp477_only_a_unique_member_owner_can_receive_the_refutation() {
    let (a, b, member) = (d(1), d(2), d(3));
    for second in [a, b] {
        let mut blobs = BTreeMap::new();
        let mut items = Vec::new();
        for (observer, owner) in [(d(4), a), (d(5), second)] {
            let ownership = OwnershipFact {
                entities: vec![
                    owned(a, KeyKind::Class, "legacy::A", false),
                    owned(b, KeyKind::Class, "legacy::B", false),
                    OwnershipEntry {
                        is_unit: false,
                        unit: Some(owner),
                        ..owned(member, KeyKind::Function, "legacy::member", false)
                    },
                ],
                local: vec![],
            };
            let blob = FactBlob::new(
                b"/src/shared.h".to_vec(),
                vec![ownership.into_row(), members_row(&[a, b])],
            );
            let id = put_blob(&mut blobs, &blob);
            items.push((observer, Some(make_shard(observer, true, vec![id]))));
        }
        let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        let result = fold(&VecShards { items }, &blobs, &NoFiles, &mut opts).unwrap();
        assert_eq!(result.mover_units, [a, b]);
        let expected = if second == a { BTreeMap::from([(member, a)]) } else { BTreeMap::new() };
        assert_eq!(result.member_owners, expected);
    }
}

/// The name ranges of `namespace <a>::<b> { int x, y; }` in `/src/n.cpp`.
fn nested_names(path: [&str; 2]) -> [(u64, u64); 2] {
    let outer = (10, 10 + path[0].len() as u64);
    [outer, (outer.1 + 2, outer.1 + 2 + path[1].len() as u64)]
}

/// One instance that reads that opening, with a role row per component.
fn nested_name_instance(path: [&str; 2], [outer, inner]: [(u64, u64); 2]) -> TInst {
    inst_roles(vec![role(&path[..1], 0, (0, 2), Some(outer)), role(&path, 0, (1, 2), Some(inner))])
}

/// The roots of `/src/n.cpp`, whose one opening `namespace <a>::<b> { int x, y; }`
/// is a member block of the path `a::b`. `observers` holds the instances of each reader.
fn nested_name_root(
    from: &str,
    to: &str,
    path: [&str; 2],
    observers: Vec<Vec<TInst>>,
) -> Vec<slip_reduce::fold::DeclarationRoot> {
    let rule = MigrateRule::parse(from, to).unwrap();
    let [_, inner] = nested_names(path);
    let body = inner.1 + 2;
    let opening = NamespaceOpening {
        body_lo: body,
        body_hi: body + 11,
        close_offset: body + 12,
        name: Some(inner),
        ..x_opening(&path, false, &[(body + 1, body + 7, d(1)), (body + 8, body + 10, d(2))])
    };
    let namespace_path: Vec<_> = path.iter().map(|c| c.as_bytes().to_vec()).collect();
    let entities = [(1, "x"), (2, "y")]
        .map(|(n, name)| OwnershipEntry {
            namespace_path: namespace_path.clone(),
            ..owned(d(n), KeyKind::Variable, &format!("{}::{}::{name}", path[0], path[1]), false)
        })
        .to_vec();
    let file = b"/src/n.cpp".to_vec();
    let mut store = BTreeMap::new();
    let mut items = Vec::new();
    for (i, instances) in observers.into_iter().enumerate() {
        let mut rows = vec![OwnershipFact { entities: entities.clone(), local: vec![] }.into_row()];
        // The first observer records the opening for all: another one may read it
        // only through a linkage block, which gives it no opening of its own.
        if i == 0 {
            rows.push(MembersFact { openings: vec![opening.clone()], outside: vec![] }.into_row());
        }
        rows.push(build_reading(&[], instances).into_row());
        let blobs = vec![put_blob(&mut store, &FactBlob::new(file.clone(), rows))];
        let facts = Facts { rule: rule.clone(), pp_complete: true, blobs };
        let id = d(20 + u8::try_from(i).unwrap());
        items.push((id, Some(make_shard_full(id, Phase::Map, Some(facts), None))));
    }
    let shards = VecShards { items };
    let mut opts = FoldOptions::new(rule, no_owned(), Wraps::Wired, Derived::Unwired);
    opts.physical_only = true;
    let mut table = fold(&shards, &store, &NoFiles, &mut opts).unwrap().physical.unwrap();
    assert_eq!(table.roots.keys().collect::<Vec<_>>(), [&file]);
    table.roots.remove(&file).unwrap()
}

/// `spec/migrate.md` §4.4. A nested-name opening writes a name per component, and the
/// root moves by the one the rule names: only its range is recorded as the root's site.
#[test]
fn wp568_root_sites_hold_only_the_component_the_rule_names() {
    for (from, to, path, site) in [
        // The rule names the last component, its parent is written before it.
        ("outer::legacy", "outer::acme", ["outer", "legacy"], (17, 23)),
        // The rule names the first component, a namespace below it follows.
        ("legacy", "acme", ["legacy", "detail"], (10, 16)),
        // Both components have the rule's last name. The path decides.
        ("legacy", "acme", ["legacy", "legacy"], (10, 16)),
        ("legacy::legacy", "legacy::acme", ["legacy", "legacy"], (18, 24)),
    ] {
        let one = vec![vec![nested_name_instance(path, nested_names(path))]];
        let roots = nested_name_root(from, to, path, one);
        let [root] = roots.as_slice() else { panic!("{from}: {roots:?}") };
        assert_eq!(root.open, 0, "{from}: {path:?}");
        assert_eq!(root.units, BTreeSet::from([d(1), d(2)]), "{from}: {path:?}");
        assert_eq!(root.sites, BTreeSet::from([site]), "{from}: {path:?}");
    }
}

/// The sites recorded for `namespace outer::legacy { int x, y; }`, `outer::legacy`
/// moving to `outer::acme`, from the instances of each observer.
fn outer_legacy_sites(observers: Vec<Vec<TInst>>) -> BTreeSet<(u64, u64)> {
    let roots = nested_name_root("outer::legacy", "outer::acme", ["outer", "legacy"], observers);
    let [root] = roots.as_slice() else { panic!("{roots:?}") };
    root.sites.clone()
}

/// `inst` read through a linkage block, which records no opening of its own.
fn through_linkage_block(mut inst: TInst) -> TInst {
    for (_, row) in &mut inst.roles {
        row.complete = Some(RoleGap::LinkageBlock);
    }
    inst
}

/// The name another instance or another observer reads at the opening is a site too.
#[test]
fn wp568_root_sites_join_every_instance_and_observer() {
    let path = ["outer", "legacy"];
    let a = nested_name_instance(path, nested_names(path));
    let b = through_linkage_block(nested_name_instance(path, [(10, 15), (16, 22)]));
    let both = BTreeSet::from([(16, 22), (17, 23)]);
    assert_eq!(outer_legacy_sites(vec![vec![a.clone(), b.clone()]]), both);
    assert_eq!(outer_legacy_sites(vec![vec![a], vec![b]]), both);
}

/// The bytes of `namespace <a>::<b>` read again inside `parent`. Neither component is the
/// rule's `<a>::<b>` there, although the path of the first, `<parent>::<a>`, is as long.
/// It differs from the rule's in both names, in the last only, and in the first only.
#[test]
fn wp568_root_sites_leave_out_another_path_of_the_rules_length() {
    for (parent, path, site) in [
        ("wrap", ["outer", "legacy"], (17, 23)),
        ("outer", ["outer", "legacy"], (17, 23)),
        ("wrap", ["legacy", "legacy"], (18, 24)),
    ] {
        let [outer, inner] = nested_names(path);
        let wrapped = through_linkage_block(inst_roles(vec![
            role(&[parent, path[0]], 0, (0, 2), Some(outer)),
            role(&[parent, path[0], path[1]], 0, (1, 2), Some(inner)),
        ]));
        let plain = nested_name_instance(path, [outer, inner]);
        let (from, to) = (path.join("::"), format!("{}::acme", path[0]));
        let roots = nested_name_root(&from, &to, path, vec![vec![plain, wrapped]]);
        let [root] = roots.as_slice() else { panic!("{parent}: {roots:?}") };
        assert_eq!(root.sites, BTreeSet::from([site]), "{parent}: {path:?}");
    }
}

/// The fold reads the blobs of the units in the order of their digests (`BTreeMap` in
/// `fold`). A digest covers the path of the file, and the extracted fixtures of WP-780
/// lie in a scratch directory with the process id in its name. So which of their units
/// comes last changes from run to run. Here another use holds the class, be its blob
/// before or after that of the unit that only places the class.
#[test]
fn another_use_of_a_class_allocation_function_holds_the_class_in_either_order_of_the_units() {
    let (class, new) = (d(1), d(11));
    // `n` is the key of a definition that says nothing of the class. It is there
    // for the digest alone.
    let blob = |n: u8, class_allocation: Vec<Digest>| {
        let member = member(new, class, false, "legacy::C::operator new");
        let used = vec![OdrUsed { key: new, name: "legacy::C::operator new".to_owned() }];
        let rows = vec![
            DefinedFact {
                defined: vec![d(n)],
                declared_only: Vec::new(),
                declared_only_members: vec![member],
            }
            .into_row(),
            members_row(&[class]),
            OdrUsesFact { used, unknown: Vec::new(), class_allocation }.into_row(),
        ];
        FactBlob::new(b"/src/c.h".to_vec(), rows)
    };
    let mut store = BTreeMap::new();
    let constructor = put_blob(&mut store, &blob(100, vec![new]));
    let held = |blobs: [Digest; 2], store: &BTreeMap<Digest, Vec<u8>>| {
        let [one, two] = blobs.map(|blob| vec![blob]);
        let shards = VecShards {
            items: vec![
                (d(0x10), Some(make_shard(d(0x10), true, one))),
                (d(0x20), Some(make_shard(d(0x20), true, two))),
            ],
        };
        let mut options = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
        options.closed_world = true;
        fold(&shards, store, &NoFiles, &mut options).unwrap().stay_set.contains(&class)
    };
    assert!(!held([constructor; 2], &store));
    for first in [true, false] {
        let mut others = (101..=200).map(|n| put_blob(&mut store, &blob(n, Vec::new())));
        let other = others.find(|&other| (other < constructor) == first).unwrap();
        assert!(held([constructor, other], &store), "first: {first}");
        assert!(held([other, constructor], &store), "first: {first}");
    }
}

#[path = "fold_cases/plan_gaps.rs"]
mod plan_gaps;
