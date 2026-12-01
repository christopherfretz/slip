//! Review probes for WP-226 (PR #75). Not for merge.

use std::collections::BTreeMap;

use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    FactBlob, FactRow, Facts, HoldClass, HoldRoute, HoldRow, LookupHoldsFact, MemberUnit,
    MembersFact, MigrateRule, NamespaceOpening, OwnershipEntry, OwnershipFact, Policy, RouteKind,
    StayReason, UnitRef,
};
use slip_model::{Digest, Outcome, Phase, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::fold::{FoldError, FoldOptions, FoldOutput, NoFiles, fold};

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
        facts: Some(Facts { rule: rule(), pp_complete: true, blobs }),
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        cmdline_skipped: None,
        read_only_cuts: None,
    }
    .to_bytes()
}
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
                members: vec![MemberUnit { lo: base + 2, hi: base + 7, key }],
                barriers: Vec::new(),
                has_skipped_group: false,
                in_included_root: false,
                unkeyed: Vec::new(),
            }
        })
        .collect();
    MembersFact { openings, outside: Vec::new() }.into_row()
}
fn ent(key: Digest, name: &str) -> OwnershipEntry {
    OwnershipEntry {
        key,
        kind: KeyKind::Class,
        dependency: false,
        is_unit: true,
        unit: None,
        name: name.to_owned(),
        namespace_path: vec![b"legacy".to_vec()],
    }
}
fn holds_row(mut rows: Vec<HoldRow>) -> FactRow {
    for r in &mut rows {
        for route in &mut r.routes {
            if let RouteKind::AdlNs { bringers } = &mut route.kind {
                bringers.sort();
            }
        }
        r.routes.sort();
    }
    rows.sort_by(|a, b| (&a.routes, &a.holder).cmp(&(&b.routes, &b.holder)));
    LookupHoldsFact { rows }.into_row()
}
/// `extra` entities: ownership entries without a members unit of their own.
fn run(
    units: &[(Digest, &str)],
    extra: Vec<OwnershipEntry>,
    holds: Vec<HoldRow>,
    policy: &str,
) -> Result<FoldOutput, FoldError> {
    let mut ents: Vec<OwnershipEntry> = units.iter().map(|&(k, n)| ent(k, n)).collect();
    ents.extend(extra);
    ents.sort_by_key(|e| e.key);
    let keys: Vec<Digest> = units.iter().map(|u| u.0).collect();
    let mut keys_sorted = keys.clone();
    keys_sorted.sort();
    let mut rows = vec![
        OwnershipFact { entities: ents, local: Vec::new() }.into_row(),
        members_row(&keys_sorted),
        holds_row(holds),
    ];
    rows.sort_by_key(|r| r.kind);
    let mut store = BTreeMap::new();
    let bytes = FactBlob::new(b"/src/p.h".to_vec(), rows).to_bytes();
    let id = content_digest(&bytes);
    store.insert(id, bytes);
    let shards = VecShards { items: vec![(d(0x10), Some(make_shard(d(0x10), vec![id])))] };
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse(policy).unwrap();
    fold(&shards, &store, &NoFiles, &mut opts)
}
fn adl(found: UnitRef, bringers: Vec<UnitRef>) -> HoldRoute {
    HoldRoute { found, kind: RouteKind::AdlNs { bringers } }
}
fn row(site: u64, holder: Option<UnitRef>, routes: Vec<HoldRoute>) -> HoldRow {
    HoldRow { class: HoldClass::HOp, site, holder, routes }
}

/// Q3: a keyed UnitRef naming no unit the fold knows, on a row that is "alive" because the
/// unknown key is taken as moving. Expect fail closed (never a silent move, WA3 class).
#[test]
fn zz_r226_unknown_unit_alive_is_silent() {
    let (k_op, k_ghost) = (d(1), d(9));
    let r = row(5, None, vec![adl(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(k_ghost)])]);
    let out = run(&[(k_op, "legacy::op")], vec![], vec![r], "");
    println!("unknown-alive: {:?}", out.as_ref().map(|o| o.stay_set.clone()));
    assert!(out.is_err(), "row naming an unknown unit folded silently: {out:?}");
}

/// Q3: the unknown key would have to stay -> S4Adl adds it -> unit_unknown (fail closed).
#[test]
fn zz_r226_unknown_unit_added_fails_closed() {
    let (k_op, k_ghost) = (d(1), d(9));
    let r = row(5, None, vec![adl(UnitRef::Keyed(k_op), vec![UnitRef::Keyed(k_ghost)])]);
    let out = run(&[(k_op, "legacy::op")], vec![], vec![r], "stay legacy::op\n");
    println!("unknown-added: {out:?}");
    assert!(matches!(out, Err(FoldError::UnitUnknown { .. })), "{out:?}");
}

/// Q3: a row naming a non-unit entity (SF-I2 member, unit U). S4Adl sees it as moving during
/// the fixed point; the guard sees it staying after the SF-I2 join. U stays by policy, the
/// bringer moves: the rule does not repair, the guard fails the fold.
#[test]
fn zz_r226_non_unit_key_rule_and_guard_disagree() {
    let (k_u, k_b, k_m) = (d(1), d(2), d(3));
    let member = OwnershipEntry {
        key: k_m,
        kind: KeyKind::Function,
        dependency: false,
        is_unit: false,
        unit: Some(k_u),
        name: "legacy::U::m".to_owned(),
        namespace_path: vec![b"legacy".to_vec()],
    };
    let r = row(7, None, vec![adl(UnitRef::Keyed(k_m), vec![UnitRef::Keyed(k_b)])]);
    let out = run(&[(k_u, "legacy::U"), (k_b, "legacy::B")], vec![member], vec![r], "stay legacy::U\n");
    println!("non-unit: {:?}", out.as_ref().map(|o| (o.stay_set.clone(), o.notes.clone())));
    if let Ok(o) = &out {
        assert!(o.stay_set.contains(&k_b), "B must stay: m's text stays with U");
    }
}

/// Q2: batched per-step repairs over-add. R1 needs z; R2 (bringers b < z) picks b in the
/// same step although z (added by R1) would satisfy it.
#[test]
fn zz_r226_batched_over_add() {
    let (k_f, k_g, k_b, k_z) = (d(1), d(2), d(3), d(9));
    let units = [(k_f, "legacy::F"), (k_g, "legacy::G"), (k_b, "legacy::B"), (k_z, "legacy::Z")];
    let r1 = row(1, None, vec![adl(UnitRef::Keyed(k_f), vec![UnitRef::Keyed(k_z)])]);
    let r2 = row(2, None, vec![adl(UnitRef::Keyed(k_g), vec![UnitRef::Keyed(k_b), UnitRef::Keyed(k_z)])]);
    let out = run(&units, vec![], vec![r1, r2], "stay legacy::F\nstay legacy::G\n").unwrap();
    println!("batched: {:?} notes {:?}", out.stay_set, out.notes);
    // Records behaviour: {b, z} both S4Adl; {z} alone would suffice.
    assert!(out.stay_set.contains(&k_z));
    assert!(out.stay_set.contains(&k_b), "batched semantics (over-add) as specified");
}

/// Q1 (clang case F): ord_udir with a Fixed found (`using namespace ::ext;` inside the root):
/// directive and holder moving together keep the route in C++ (clang 19), but the fold
/// forces both to stay.
#[test]
fn zz_r226_udir_fixed_found_over_holds() {
    let (k_d, k_h) = (d(1), d(2));
    let r = row(
        3,
        Some(UnitRef::Keyed(k_h)),
        vec![HoldRoute { found: UnitRef::Fixed, kind: RouteKind::OrdUdir { directive: UnitRef::Keyed(k_d) } }],
    );
    let out = run(&[(k_d, "legacy::D"), (k_h, "legacy::u")], vec![], vec![r], "").unwrap();
    println!("udir-fixed: {:?}", out.stay_set);
    assert!(out.stay_set.contains(&k_d) && out.stay_set.contains(&k_h), "over-hold recorded");
}

/// Q1 (clang case D, inline root): adl_ns with Fixed found and a keyed bringer: the bringer
/// must stay (clang 19: moving it loses `outer::f`).
#[test]
fn zz_r226_inline_root_fixed_found_holds_bringer() {
    let k_b = d(1);
    let r = row(4, None, vec![adl(UnitRef::Fixed, vec![UnitRef::Keyed(k_b)])]);
    let out = run(&[(k_b, "legacy::B")], vec![], vec![r], "").unwrap();
    assert_eq!(out.stay_set.get(&k_b), Some(&[StayReason::S4Adl][..]));
}

/// Q4: two rows that differ only by class (h_op vs h_named) are a duplicate on the wire.
#[test]
fn zz_r226_class_is_not_in_dedup_key() {
    let k = d(1);
    let mk = |class| HoldRow {
        class,
        site: 1,
        holder: None,
        routes: vec![adl(UnitRef::Keyed(k), vec![UnitRef::Pinned])],
    };
    let f = LookupHoldsFact { rows: vec![mk(HoldClass::HOp), mk(HoldClass::HNamed)] };
    println!("validate: {:?}", f.validate());
    assert!(f.validate().is_err());
}

/// M9 killer: equal (len, rank) repairs where the canonically first route (bringers [K1])
/// has the larger repair key {K9}; least key must pick {K5}.
#[test]
fn zz_r226_least_key_not_first_route() {
    let (k1, k2, k5, k9) = (d(1), d(2), d(5), d(9));
    let units = [(k1, "legacy::A"), (k2, "legacy::B"), (k5, "legacy::C"), (k9, "legacy::D")];
    let r = row(
        8,
        None,
        vec![
            adl(UnitRef::Keyed(k9), vec![UnitRef::Keyed(k1)]),
            adl(UnitRef::Keyed(k2), vec![UnitRef::Keyed(k5)]),
        ],
    );
    let out = run(&units, vec![], vec![r], "stay legacy::A\nstay legacy::B\n").unwrap();
    assert_eq!(out.stay_set.get(&k5), Some(&[StayReason::S4Adl][..]));
    assert!(!out.stay_set.contains(&k9), "least key, not first route");
}
