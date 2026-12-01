//! Review-226b probes (PR #75 FR1). Not for merge.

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

use slip_model::migrate::local_unit_key;

fn ent2(key: Digest, name: &str, dependency: bool, is_unit: bool, unit: Option<Digest>) -> OwnershipEntry {
    OwnershipEntry {
        key,
        kind: KeyKind::Class,
        dependency,
        is_unit,
        unit,
        name: name.to_owned(),
        namespace_path: vec![b"legacy".to_vec()],
    }
}

/// One blob: file, program-wide entities, local entities, member keys, hold rows.
struct B {
    file: &'static [u8],
    ents: Vec<OwnershipEntry>,
    locals: Vec<OwnershipEntry>,
    members: Vec<Digest>,
    holds: Vec<HoldRow>,
}
fn blob(b: B) -> FactBlob {
    let mut ents = b.ents;
    ents.sort_by_key(|e| e.key);
    let mut locals = b.locals;
    locals.sort_by_key(|e| e.key);
    let mut rows = Vec::new();
    if !ents.is_empty() || !locals.is_empty() {
        rows.push(OwnershipFact { entities: ents, local: locals }.into_row());
    }
    let mut m = b.members;
    m.sort();
    m.dedup();
    if !m.is_empty() {
        rows.push(members_row(&m));
    }
    if !b.holds.is_empty() {
        rows.push(holds_row(b.holds));
    }
    rows.sort_by_key(|r| r.kind);
    FactBlob::new(b.file.to_vec(), rows)
}
/// Observers in the given order: (observer id, blobs).
fn run_obs(obs: Vec<(Digest, Vec<FactBlob>)>, policy: &str, opts: Option<&mut FoldOptions>) -> Result<FoldOutput, FoldError> {
    let mut store = BTreeMap::new();
    let mut items = Vec::new();
    for (o, blobs) in obs {
        let mut ids = Vec::new();
        for b in blobs {
            let bytes = b.to_bytes();
            let id = content_digest(&bytes);
            store.insert(id, bytes);
            ids.push(id);
        }
        items.push((o, Some(make_shard(o, ids))));
    }
    let shards = VecShards { items };
    match opts {
        Some(o) => fold(&shards, &store, &NoFiles, o),
        None => {
            let mut o = FoldOptions::new(rule());
            o.policy = Policy::parse(policy).unwrap();
            fold(&shards, &store, &NoFiles, &mut o)
        }
    }
}

// ---------------------------------------------------------------- Q1 accepts too much

/// K is a unit in observer A (member there) and an SF-I2 non-unit in observer B.
/// ever_unit is an OR: accepted, and SF-I2 skips it too (consistent).
#[test]
fn zz_r226b_unit_in_one_observer_only() {
    let (k, b, u) = (d(1), d(2), d(3));
    let row = row(5, None, vec![adl(UnitRef::Keyed(k), vec![UnitRef::Keyed(b)])]);
    let mk = |k_member: bool| {
        let mut ma = vec![b];
        if k_member {
            ma.push(k);
        }
        vec![
            (d(0x10), vec![blob(B { file: b"/src/a.h", ents: vec![ent2(k, "legacy::K", false, true, None), ent2(b, "legacy::B", false, true, None)], locals: vec![], members: ma, holds: vec![row.clone()] })]),
            (d(0x11), vec![blob(B { file: b"/src/b.h", ents: vec![ent2(k, "legacy::K", false, false, Some(u)), ent2(u, "legacy::U", false, true, None)], locals: vec![], members: vec![u], holds: vec![] })]),
        ]
    };
    let out = run_obs(mk(true), "stay legacy::B\n", None);
    println!("unit-in-one/member: {:?}", out.as_ref().map(|o| o.stay_set.clone()));
    assert_eq!(out.unwrap().stay_set.get(&k), Some(&[StayReason::S4Adl][..]));
    let out = run_obs(mk(false), "stay legacy::B\n", None);
    println!("unit-in-one/not member: {out:?}");
    assert!(matches!(out, Err(FoldError::UnitUnknown { key, .. }) if key == k));
}

/// K is a dependency unit in observer A and owned in observer B.
#[test]
fn zz_r226b_dependency_and_owned() {
    let (f, k) = (d(1), d(2));
    let row = row(5, None, vec![adl(UnitRef::Keyed(f), vec![UnitRef::Keyed(k)])]);
    let mk = |k_member: bool| {
        let mut mb = vec![];
        if k_member {
            mb.push(k);
        }
        vec![
            (d(0x10), vec![blob(B { file: b"/src/a.h", ents: vec![ent2(f, "legacy::F", false, true, None), ent2(k, "legacy::K", true, true, None)], locals: vec![], members: vec![f], holds: vec![row.clone()] })]),
            (d(0x11), vec![blob(B { file: b"/src/b.h", ents: vec![ent2(k, "legacy::K", false, true, None)], locals: vec![], members: mb, holds: vec![] })]),
        ]
    };
    let out = run_obs(mk(true), "stay legacy::F\n", None);
    println!("dep+owned/member: {:?}", out.as_ref().map(|o| o.stay_set.clone()));
    assert_eq!(out.unwrap().stay_set.get(&k), Some(&[StayReason::S1Dependency][..]));
    let out = run_obs(mk(false), "stay legacy::F\n", None);
    println!("dep+owned/not member: {out:?}");
    assert!(matches!(out, Err(FoldError::UnitUnknown { key, .. }) if key == k));
}

/// TU-local unit of a header named from another file's row: legitimate (the header's
/// static is visible in the .cpp), accepted. A scoped key for the wrong file: rejected.
#[test]
fn zz_r226b_tu_local_cross_file() {
    let (f, r) = (d(1), d(0x40));
    let scoped_h = local_unit_key(&r, b"/src/a.h");
    let scoped_c = local_unit_key(&r, b"/src/b.cpp");
    let mk = |key: Digest| {
        let rw = row(5, None, vec![adl(UnitRef::Keyed(f), vec![UnitRef::Keyed(key)])]);
        vec![(
            d(0x10),
            vec![
                blob(B { file: b"/src/a.h", ents: vec![], locals: vec![ent2(r, "legacy::(anon)::R", false, true, None)], members: vec![scoped_h], holds: vec![] }),
                blob(B { file: b"/src/b.cpp", ents: vec![ent2(f, "legacy::F", false, true, None)], locals: vec![], members: vec![f], holds: vec![rw] }),
            ],
        )]
    };
    let out = run_obs(mk(scoped_h), "stay legacy::F\n", None).unwrap();
    assert_eq!(out.stay_set.get(&scoped_h), Some(&[StayReason::S4Adl][..]));
    assert!(out.stay_set.contains_local(&r, b"/src/a.h"));
    let out = run_obs(mk(scoped_c), "stay legacy::F\n", None);
    assert!(matches!(out, Err(FoldError::UnitUnknown { key, .. }) if key == scoped_c), "{out:?}");
}

/// TU-local DEPENDENCY unit (a `static` operator in a read-only header under the root), with
/// no MembersFact: valid, must be accepted (S1 stays it). Kills mutant MQ3.
#[test]
fn zz_r226b_tu_local_dependency_unit_accepted() {
    let (f, r) = (d(1), d(0x40));
    let scoped = local_unit_key(&r, b"/dep/d.h");
    let rw = row(5, None, vec![adl(UnitRef::Keyed(scoped), vec![UnitRef::Keyed(f)])]);
    let obs = vec![(
        d(0x10),
        vec![
            blob(B { file: b"/dep/d.h", ents: vec![], locals: vec![ent2(r, "legacy::(anon)::op", true, true, None)], members: vec![], holds: vec![] }),
            blob(B { file: b"/src/b.cpp", ents: vec![ent2(f, "legacy::F", false, true, None)], locals: vec![], members: vec![f], holds: vec![rw] }),
        ],
    )];
    let out = run_obs(obs, "", None);
    println!("tu-local dep: {out:?}");
    let out = out.unwrap();
    assert_eq!(out.stay_set.get(&scoped), Some(&[StayReason::S1Dependency][..]));
    assert_eq!(out.stay_set.get(&f), Some(&[StayReason::S4Adl][..]));
}

/// Non-unit key that a MembersFact nevertheless lists (inconsistent extract): rejected.
#[test]
fn zz_r226b_non_unit_listed_as_member_rejected() {
    let (u, m, b) = (d(1), d(2), d(3));
    let rw = row(5, None, vec![adl(UnitRef::Keyed(m), vec![UnitRef::Keyed(b)])]);
    let obs = vec![(
        d(0x10),
        vec![blob(B {
            file: b"/src/a.h",
            ents: vec![ent2(u, "legacy::U", false, true, None), ent2(m, "legacy::U::m", false, false, Some(u)), ent2(b, "legacy::B", false, true, None)],
            locals: vec![],
            members: vec![u, m, b],
            holds: vec![rw],
        })],
    )];
    let out = run_obs(obs, "stay legacy::U\n", None);
    assert!(matches!(out, Err(FoldError::UnitUnknown { key, .. }) if key == m), "{out:?}");
}

// ---------------------------------------------------------------- Q1 rejects too much (§7 shapes)

/// f1 / directive_ordinary / Fixed+Pinned / dependency found / member unit without an
/// ownership entry (content-keyed directive): all valid, all accepted.
#[test]
fn zz_r226b_design_shapes_accepted() {
    let (fe, ud, user, dir, op, dep_op, g) = (d(1), d(2), d(3), d(4), d(5), d(6), d(7));
    let r_f1 = row(1, None, vec![adl(UnitRef::Keyed(ud), vec![UnitRef::Keyed(fe)])]);
    let r_two = row(2, None, vec![adl(UnitRef::Keyed(ud), vec![UnitRef::Keyed(g)])]);
    let r_dir = HoldRow {
        class: HoldClass::HOp,
        site: 3,
        holder: Some(UnitRef::Keyed(user)),
        routes: vec![HoldRoute { found: UnitRef::Keyed(op), kind: RouteKind::OrdUdir { directive: UnitRef::Keyed(dir) } }],
    };
    let r_fixed = HoldRow {
        class: HoldClass::HRo,
        site: 4,
        holder: Some(UnitRef::Pinned),
        routes: vec![HoldRoute { found: UnitRef::Fixed, kind: RouteKind::OrdNs }, adl(UnitRef::Pinned, vec![UnitRef::Keyed(fe)])],
    };
    let r_dep = row(6, None, vec![adl(UnitRef::Keyed(dep_op), vec![UnitRef::Keyed(g)])]);
    let mut ud_ent = ent2(ud, "legacy::operator|", false, true, None);
    ud_ent.kind = KeyKind::UsingDeclaration;
    let obs = vec![(
        d(0x10),
        vec![
            blob(B {
                file: b"/src/a.h",
                ents: vec![ent2(fe, "legacy::F", false, true, None), ent2(g, "legacy::G", false, true, None), ud_ent, ent2(user, "legacy::user", false, true, None), ent2(op, "legacy::d::op", false, true, None)],
                locals: vec![],
                // `dir` is in a MembersFact with no ownership entry.
                members: vec![fe, g, ud, user, op, dir],
                holds: vec![r_f1, r_two, r_dir, r_fixed],
            }),
            blob(B { file: b"/dep/r.h", ents: vec![ent2(dep_op, "legacy::dep_op", true, true, None)], locals: vec![], members: vec![], holds: vec![r_dep] }),
        ],
    )];
    let out = run_obs(obs, "stay legacy::F\nstay legacy::user\n", None);
    println!("design shapes: {:?}", out.as_ref().map(|o| (o.stay_set.clone(), o.notes.clone())));
    let out = out.unwrap();
    assert_eq!(out.stay_set.get(&ud), Some(&[StayReason::S4Adl][..]));
    assert_eq!(out.stay_set.get(&g), Some(&[StayReason::S4Adl][..]));
    assert!(out.stay_set.contains(&op) && out.stay_set.contains(&dir));
}

/// Fail closed before any state: a failed fold (unknown key) then a good fold with the
/// SAME options equals a fresh fold, notes included.
#[test]
fn zz_r226b_fail_closed_then_reuse_options() {
    let (f, b, ghost) = (d(1), d(2), d(9));
    let good = |extra: Option<HoldRow>| {
        let mut holds = vec![row(5, None, vec![adl(UnitRef::Keyed(f), vec![UnitRef::Keyed(b)])])];
        holds.extend(extra);
        vec![(
            d(0x10),
            vec![blob(B { file: b"/src/a.h", ents: vec![ent2(f, "legacy::F", false, true, None), ent2(b, "legacy::B", false, true, None)], locals: vec![], members: vec![f, b], holds })],
        )]
    };
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse("stay legacy::F\n").unwrap();
    let bad = run_obs(good(Some(row(1, None, vec![adl(UnitRef::Keyed(b), vec![UnitRef::Keyed(ghost)])]))), "", Some(&mut opts));
    assert!(matches!(bad, Err(FoldError::UnitUnknown { key, .. }) if key == ghost), "{bad:?}");
    let reused = run_obs(good(None), "", Some(&mut opts)).unwrap();
    let fresh = run_obs(good(None), "stay legacy::F\n", None).unwrap();
    assert_eq!(reused.root_digest, fresh.root_digest);
    assert_eq!(reused.notes, fresh.notes);
    assert_eq!(reused.stay_set.get(&b), Some(&[StayReason::S4Adl][..]));
}

// ---------------------------------------------------------------- Q2 determinism

/// Three observers, four files, chains and shared witnesses. Permute observer order, observer
/// ids and blob digest order (salt rows that are always alive): stay set, notes, root equal.
#[test]
fn zz_r226b_order_independence() {
    let ks: Vec<Digest> = (1..=8).map(d).collect();
    let names = ["legacy::A", "legacy::B", "legacy::C", "legacy::D", "legacy::E", "legacy::F", "legacy::G", "legacy::H"];
    let ents: Vec<OwnershipEntry> = ks.iter().zip(names).map(|(&k, n)| ent2(k, n, false, true, None)).collect();
    let k = |i: usize| UnitRef::Keyed(ks[i]);
    let rows_a = vec![
        row(10, None, vec![adl(k(0), vec![k(1), k(2)])]),
        HoldRow { class: HoldClass::HImp, site: 20, holder: Some(k(3)), routes: vec![HoldRoute { found: k(1), kind: RouteKind::OrdNs }, adl(k(4), vec![k(5)])] },
    ];
    let rows_b = vec![
        HoldRow { class: HoldClass::HNamed, site: 5, holder: None, routes: vec![adl(k(0), vec![k(2)])] },
        HoldRow { class: HoldClass::HDep, site: 7, holder: Some(k(6)), routes: vec![HoldRoute { found: k(7), kind: RouteKind::OrdUdir { directive: k(5) } }] },
    ];
    let rows_c = vec![row(1, None, vec![adl(k(0), vec![k(1)])]), row(2, None, vec![adl(k(4), vec![k(6)])])];
    let mk = |salt: u64, perm: &[usize], ids: &[u8]| {
        let salt_row = |s: u64| row(1000 + s, None, vec![adl(UnitRef::Pinned, vec![UnitRef::Fixed])]);
        let mut ra = rows_a.clone();
        ra.push(salt_row(salt));
        let mut rb = rows_b.clone();
        rb.push(salt_row(salt * 3 + 1));
        let mut rc = rows_c.clone();
        rc.push(salt_row(salt * 7 + 2));
        let o: Vec<Vec<FactBlob>> = vec![
            vec![
                blob(B { file: b"/src/a.h", ents: ents.clone(), locals: vec![], members: ks.clone(), holds: ra.clone() }),
                blob(B { file: b"/src/c.h", ents: vec![], locals: vec![], members: vec![], holds: rc.clone() }),
            ],
            vec![
                blob(B { file: b"/src/b.h", ents: vec![], locals: vec![], members: vec![], holds: rb.clone() }),
                blob(B { file: b"/src/a.h", ents: ents.clone(), locals: vec![], members: ks.clone(), holds: ra.clone() }),
            ],
            vec![blob(B { file: b"/src/c.h", ents: vec![], locals: vec![], members: vec![], holds: rc })],
        ];
        perm.iter().map(|&i| (d(ids[i]), o[i].clone())).collect::<Vec<_>>()
    };
    let perms: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    let mut base: Option<(Vec<(Digest, Vec<StayReason>)>, Vec<String>)> = None;
    for salt in 0..6u64 {
        for p in &perms {
            for ids in [[0x10u8, 0x11, 0x12], [0x22, 0x21, 0x20]] {
                let out = run_obs(mk(salt, p, &ids), "stay legacy::A\nstay legacy::D\n", None).unwrap();
                let ss: Vec<(Digest, Vec<StayReason>)> = out.stay_set.entries.iter().map(|e| (e.key, e.reasons.clone())).collect();
                let got = (ss, out.notes.clone());
                match &base {
                    None => {
                        println!("order base: {got:?}");
                        base = Some(got);
                    }
                    Some(b) => assert_eq!(b, &got, "salt {salt} perm {p:?} ids {ids:?}"),
                }
            }
        }
    }
}

/// from_rows: every permutation of rows with duplicate (routes, holder) at different
/// (class, site), and unsorted bringers/routes, gives byte-identical facts.
#[test]
fn zz_r226b_from_rows_permutations() {
    let r = |class, site, b: Vec<u8>, h: Option<UnitRef>, ord: bool| {
        let mut routes = vec![adl(UnitRef::Keyed(d(1)), b.into_iter().map(|x| UnitRef::Keyed(d(x))).collect())];
        if ord {
            routes.insert(0, HoldRoute { found: UnitRef::Keyed(d(4)), kind: RouteKind::OrdNs });
        }
        HoldRow { class, site, holder: h, routes }
    };
    let rows = vec![
        r(HoldClass::HNamed, 1, vec![3, 2], None, false),
        r(HoldClass::HOp, 9, vec![2, 3, 3], None, false),
        r(HoldClass::HOp, 4, vec![2, 3], None, false),
        r(HoldClass::HDep, 2, vec![2], Some(UnitRef::Keyed(d(5))), true),
        r(HoldClass::HDep, 2, vec![2], Some(UnitRef::Pinned), true),
    ];
    let base = LookupHoldsFact::from_rows(rows.clone()).unwrap();
    println!("from_rows: {base:?}");
    assert_eq!(base.rows.len(), 3);
    assert_eq!((base.rows[0].class, base.rows[0].site), (HoldClass::HDep, 2));
    let pick = base.rows.iter().find(|x| x.holder.is_none()).unwrap();
    assert_eq!((pick.class, pick.site), (HoldClass::HOp, 4));
    let n = rows.len();
    let mut idx: Vec<usize> = (0..n).collect();
    // Heap's algorithm.
    let mut c = vec![0usize; n];
    let mut i = 0;
    while i < n {
        if c[i] < i {
            if i % 2 == 0 { idx.swap(0, i) } else { idx.swap(c[i], i) }
            let perm: Vec<HoldRow> = idx.iter().map(|&j| rows[j].clone()).collect();
            assert_eq!(LookupHoldsFact::from_rows(perm).unwrap().to_bytes(), base.to_bytes());
            c[i] += 1;
            i = 0;
        } else {
            c[i] = 0;
            i += 1;
        }
    }
}
