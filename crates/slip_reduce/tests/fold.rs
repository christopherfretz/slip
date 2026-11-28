//! Fold engine tests, `basis_stale`, consulted-entry remapping, pluggable
//! `FoldRule` extensibility, and the cost-guide benchmark
//! (`spec/migrate.md` §4–§6, `docs/wp/WP-175.md`).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    BasisLookup, BasisPartLoader, BlockDisposition, FactBlob, FactRow, Facts, MemberUnit,
    MembersFact, MigrateRule, NamespaceOpening, OwnershipEntry, OwnershipFact, Policy,
    PrimariesFact, PrimaryLink, StayReason,
};
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, Outcome, Phase, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::fold::{
    BasisCheckOutcome, BasisStale, FoldContext, FoldError, FoldOptions, FoldRule, NoFiles, fold,
    observers_to_remap, verify_basis,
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

fn make_shard(observer: Digest, pp_complete: bool, mut blobs: Vec<Digest>) -> Vec<u8> {
    blobs.sort();
    blobs.dedup();
    let shard = Shard {
        observer,
        phase: Phase::Map,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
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
        facts: Some(Facts { rule: rule(), pp_complete, blobs }),
        consulted: None,
    };
    shard.to_bytes()
}

fn put_blob(store: &mut BTreeMap<Digest, Vec<u8>>, blob: &FactBlob) -> Digest {
    let bytes = blob.to_bytes();
    let id = content_digest(&bytes);
    store.entry(id).or_insert(bytes);
    id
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
                            name: "legacy::A".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: b,
                            kind: KeyKind::PartialSpecialisation,
                            dependency: false,
                            name: "legacy::B".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: c,
                            kind: KeyKind::Specialisation,
                            dependency: false,
                            name: "legacy::C".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: e,
                            kind: KeyKind::DeductionGuide,
                            dependency: false,
                            name: "legacy::D".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                }
                .into_row(),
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
    let mut opts = FoldOptions::new(rule());
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();

    assert!(out.stay_set.contains(&a));
    assert_eq!(out.stay_set.get(&b), Some(&[StayReason::S7Primary][..]));
    assert_eq!(out.stay_set.get(&c), Some(&[StayReason::S7Primary][..]));
    assert_eq!(out.stay_set.get(&e), Some(&[StayReason::S7Primary][..]));
    // 3 iterations added B, C, D; 4th iteration converged with no changes.
    assert!(out.fixed_point_steps >= 4, "expected >= 4 steps, got {}", out.fixed_point_steps);
}

// ---------------------------------------------------------------------------
// WP-175 named test: `basis-digest-stable-under-observer-order`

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
                        name: "legacy::One".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
                MembersFact {
                    openings: vec![NamespaceOpening {
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 40,
                        close_offset: 41,
                        members: vec![MemberUnit { lo: 20, hi: 35, key: d(1) }],
                        barriers: Vec::new(),
                        has_skipped_group: false,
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
                        name: "legacy::One".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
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
                        name: "legacy::Two".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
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
        let mut opts = FoldOptions::new(rule());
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
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let shards1 = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1])))] };
    let out1 = fold(&shards1, &store, &NoFiles, &mut FoldOptions::new(rule())).unwrap();

    // Fresh check succeeds.
    let ok = verify_basis(
        &out1.basis,
        &out1.parts_bytes,
        &shards1,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule()),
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
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let shards2 = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b2])))] };
    let res = verify_basis(
        &out1.basis,
        &out1.parts_bytes,
        &shards2,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule()),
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
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let shards_both = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b1]))),
        ],
    };
    let out = fold(&shards_both, &store, &NoFiles, &mut FoldOptions::new(rule())).unwrap();

    // Missing observer in round (either dropped from plan or shard None) MUST NOT fold as "saw nothing".
    let shards_one =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1])))] };
    let res = verify_basis(
        &out.basis,
        &out.parts_bytes,
        &shards_one,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule()),
    )
    .unwrap();
    assert_eq!(res_stale(res), BasisStale::ObserverMissing { observer: d(0x20) });

    // Also direct `fold` with `None` shard rejects with `MissingObserver`.
    let shards_missing = VecShards {
        items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1]))), (d(0x20), None)],
    };
    assert!(matches!(
        fold(&shards_missing, &store, &NoFiles, &mut FoldOptions::new(rule())),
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
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
            ],
        ),
    );
    let shards_ok = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![b1])))] };
    let out = fold(&shards_ok, &store, &NoFiles, &mut FoldOptions::new(rule())).unwrap();

    let shards_inc =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), false, vec![b1])))] };
    let res = verify_basis(
        &out.basis,
        &out.parts_bytes,
        &shards_inc,
        &store,
        &NoFiles,
        &mut FoldOptions::new(rule()),
    )
    .unwrap();
    assert_eq!(res_stale(res), BasisStale::PreprocessingIncomplete { observer: d(0x10) });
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
                            name: "legacy::K1".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k2,
                            kind: KeyKind::Class,
                            dependency: false,
                            name: "legacy::K2".to_owned(),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                }
                .into_row(),
            ],
        ),
    );
    let shards = VecShards {
        items: vec![
            (d(0x10), Some(make_shard(d(0x10), true, vec![b1]))),
            (d(0x20), Some(make_shard(d(0x20), true, vec![b1]))),
        ],
    };
    let old = fold(&shards, &store, &NoFiles, &mut FoldOptions::new(rule())).unwrap();

    // Observer 0x10 queries K1 (negative lookup: not in stay set!).
    let mut l1 = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert!(!l1.is_stay(&k1).unwrap());
    let c1 = l1.into_consulted();

    // Observer 0x20 queries ONLY K2 (negative lookup: not in stay set).
    let mut l2 = BasisLookup::new(&old.basis, &old.parts_bytes);
    assert!(!l2.is_stay(&k2).unwrap());
    let c2 = l2.into_consulted();

    // Round 2: policy adds `stay legacy::K1`.
    let mut opts2 = FoldOptions::new(rule());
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
                    name: "legacy::A".to_owned(),
                    namespace_path: vec![b"legacy".to_vec()],
                }],
            }
            .into_row(),
        ],
    );
    let wrong_id = d(0xEE);
    let mut store = BTreeMap::new();
    store.insert(wrong_id, blob.to_bytes());
    let shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![wrong_id])))] };
    let err = fold(&shards, &store, &NoFiles, &mut FoldOptions::new(rule())).unwrap_err();
    assert!(matches!(err, FoldError::BadBlob { blob, .. } if blob == wrong_id), "{err}");
}

// ---------------------------------------------------------------------------
// Pluggable FoldRule extensibility (WP-175 decision 3 & 4: no engine edits, no version bump)

const KIND_CUSTOM_COLLISION: u64 = 7;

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
                        name: "legacy::A".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    }],
                }
                .into_row(),
                FactRow { kind: KIND_CUSTOM_COLLISION, payload: enc.into_bytes() },
            ],
        ),
    );
    let shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![blob_id])))] };
    let mut opts = FoldOptions::new(rule());
    opts.rules.push(Box::new(CustomCollisionRule { colliding: BTreeSet::new() }));
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();

    assert_eq!(out.stay_set.get(&d(1)), Some(&[StayReason::S5Collision][..]));
    let fp = out.file_parts.get(b"/src/a.h".as_slice()).unwrap();
    assert_eq!(fp.extension(KIND_CUSTOM_COLLISION), Some(b"checked".as_slice()));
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
    calls: std::cell::RefCell<Vec<Digest>>,
}
impl BasisPartLoader for TrackedLoader<'_> {
    fn load_part(&self, digest: &Digest) -> Result<Vec<u8>, String> {
        self.calls.borrow_mut().push(*digest);
        self.parts.load_part(digest)
    }
}

#[test]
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
                            name: format!("legacy::Move_{b}"),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                        OwnershipEntry {
                            key: k_stay,
                            kind: KeyKind::Class,
                            dependency: b % 10 == 0,
                            name: format!("legacy::Stay_{b}"),
                            namespace_path: vec![b"legacy".to_vec()],
                        },
                    ],
                }
                .into_row(),
                MembersFact {
                    openings: vec![NamespaceOpening {
                        namespace_path: vec![b"legacy".to_vec()],
                        is_inline: false,
                        open_offset: 0,
                        body_lo: 18,
                        body_hi: 80,
                        close_offset: 81,
                        members: vec![
                            MemberUnit { lo: 20, hi: 45, key: k_move },
                            MemberUnit { lo: 50, hi: 75, key: k_stay },
                        ],
                        barriers: Vec::new(),
                        has_skipped_group: false,
                    }],
                }
                .into_row(),
            ],
        );
        blob_ids.push(put_blob(&mut store, &blob));
    }

    let shards = SyntheticShards { blob_ids };
    let t0 = Instant::now();
    let mut opts = FoldOptions::new(rule());
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    let elapsed = t0.elapsed();

    assert_eq!(out.basis.observers.len(), COST_NUM_SHARDS);
    assert_eq!(out.distinct_blobs, COST_NUM_BLOBS as u64);
    assert_eq!(out.total_blob_refs, (COST_NUM_SHARDS * COST_BLOBS_PER_SHARD) as u64);
    assert_eq!(out.file_parts.len(), COST_NUM_BLOBS);
    assert!(
        elapsed.as_secs_f64() < 60.0,
        "cost guide violated: fold took {:.3}s (>= 60s)",
        elapsed.as_secs_f64()
    );
    // Count mixed vs all-movers blocks (every 10th blob has a dependency stayer).
    let mixed_count = out
        .file_parts
        .values()
        .filter(|fp| fp.blocks[0].disposition == BlockDisposition::Mixed)
        .count();
    assert_eq!(mixed_count, COST_NUM_BLOBS / 10);

    // Verify BasisLookup loads ONLY the FileBasisParts of the 3 files this map job reads
    // (out of 3,000 file parts!).
    let loader =
        TrackedLoader { parts: &out.parts_bytes, calls: std::cell::RefCell::new(Vec::new()) };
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
        "WP-175 cost guide: 2400 shards x 3000 blobs ({} refs) folded in {:.3}s; map job loaded 3/3000 file parts",
        out.total_blob_refs,
        elapsed.as_secs_f64()
    );
}
