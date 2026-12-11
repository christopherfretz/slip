//! Review probe (WP-396 `only`): the `outside_only` seed covers owned units only
//! (`spec/migrate.md` §4.3: "every owned unit under `--from`, ... with `ever_owned`
//! and `ever_unit`"). A unit under `--from` that every observer reads as a
//! dependency (a read-only file) stays by S1 and is never seeded by S3.
#![allow(dead_code, unused_imports, clippy::all)]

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
    OpeningRole, OwnedRefsFact, OwnershipEntry, OwnershipFact, Policy, PolicyEntry, PolicyKind,
    PrimariesFact, PrimaryLink, ReadInstance, ReadingFact, RoleGap, RouteKind, StayReason, UnitRef,
    UnkeyedUnit, UsedDeclaredOnlyFact, local_unit_key,
};
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, FileRef, Outcome, Phase, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::fold::{
    BasisCheckOutcome, BasisStale, Derived, FailedMapSurveys, FileSource, FoldContext, FoldError,
    FoldOptions, FoldOutput, FoldRule, FrozenMapFailure, NoFiles, ObserverError, PolicyBinding,
    PolicyMatch, PolicyTargetForm, S4Adl, Wraps, check_holds, check_ties, fold, observers_to_remap,
    verify_basis, verify_basis_with_prior, verify_basis_with_surveys,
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
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        by_outcome: None,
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

fn zz_entry(key: Digest, kind: KeyKind, name: &str, ns: &[&str], dependency: bool) -> OwnershipEntry {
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
        namespace_path: ns.iter().map(|s| s.as_bytes().to_vec()).collect(),
    }
}

#[test]
fn zz_only_outside_seed_skips_dependency_units() {
    let (a, top, dep) = (d(1), d(2), d(3));
    let mut store = BTreeMap::new();
    let owned = put_blob(
        &mut store,
        &FactBlob::new(
            b"/src/a.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![
                        zz_entry(a, KeyKind::Class, "legacy::sys::A", &["legacy", "sys"], false),
                        zz_entry(top, KeyKind::Class, "legacy::Top", &["legacy"], false),
                    ],
                    local: Vec::new(),
                }
                .into_row(),
                members_row(&[a, top]),
            ],
        ),
    );
    let ro = put_blob(
        &mut store,
        &FactBlob::new(
            b"/ro/dep.h".to_vec(),
            vec![
                OwnershipFact {
                    entities: vec![zz_entry(dep, KeyKind::Class, "legacy::Dep", &["legacy"], true)],
                    local: Vec::new(),
                }
                .into_row(),
            ],
        ),
    );
    let shards =
        VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), true, vec![owned, ro])))] };
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse("only legacy::sys::*\n").unwrap();
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    assert!(!out.stay_set.contains(&a));
    assert_eq!(out.stay_set.get(&top), Some(&[StayReason::S3Policy][..]));
    // The dependency unit stays by S1 alone: the allow-list does not seed it.
    assert_eq!(out.stay_set.get(&dep), Some(&[StayReason::S1Dependency][..]));
    let n = out.counters.iter().find(|c| c.name == "m4.fold.outside_only").map(|c| c.value);
    assert_eq!(n, Some(1));
}
fn opening_at(
    path: &[&str],
    open: u64,
    body_lo: u64,
    body_hi: u64,
    members: &[(u64, u64, Digest)],
    skipped: bool,
) -> NamespaceOpening {
    NamespaceOpening {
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
