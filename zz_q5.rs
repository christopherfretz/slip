//! zz probe (review of WP-172 Stage 2, Q5): the enumeration is a function of
//! the SET of lists: blob order, duplicate blobs, different splits of one
//! file's content over 1..=3 blobs, and partitions of the passes over threads.

use std::collections::BTreeMap;

use slip_model::Digest;
use slip_model::declared::ExistingLocal;
use slip_model::digests::SCHEME;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::owned_lists::{Entry, OwnedList, Space};
use slip_reduce::existing::{Amend, Enumerated, Selected, Spaces};

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}
fn ns(parent: Parent, name: &str) -> Key {
    Key { kind: KeyKind::Namespace, parent, name: ident(name), disc: None }
}
fn fn_key(parent: &Key, name: &str, tag: u8) -> Key {
    Key {
        kind: KeyKind::Function,
        parent: Parent::Unit(parent.id()),
        name: ident(name),
        disc: Some(Digest([tag; 32])),
    }
}
fn relocate_ns(from_parent: Parent, from: &str, to_parent: Parent, to: &str) -> Rule {
    Rule {
        parent: to_parent,
        kind: KeyKind::Namespace,
        name: ident(to),
        disc: None,
        to_parent: from_parent,
        to_name: ident(from),
    }
}

/// The union content: file -> space id -> (key, opened, wide, local).
type Content = BTreeMap<String, BTreeMap<Digest, (Key, bool, Vec<Entry>, Vec<Entry>)>>;

fn universe() -> (Vec<Key>, Vec<(usize, Key, String)>) {
    let legacy = ns(Parent::Root, "legacy");
    let legacy_a = ns(Parent::Unit(legacy.id()), "a");
    let legacy_q = ns(Parent::Unit(legacy.id()), "q");
    let acme = ns(Parent::Root, "acme");
    let acme_a = ns(Parent::Unit(acme.id()), "a");
    let acme_b = ns(Parent::Unit(acme.id()), "b");
    let acme_b_c = ns(Parent::Unit(acme_b.id()), "c");
    let acme_a_x = ns(Parent::Unit(acme_a.id()), "x");
    let acme_anon = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Unit(acme.id()),
        name: Name::Anonymous,
        disc: None,
    };
    let other = ns(Parent::Root, "other");
    let spaces = vec![
        legacy, legacy_a, legacy_q, acme, acme_a, acme_b, acme_b_c, acme_a_x, acme_anon, other,
    ];
    let mut ents = Vec::new();
    let mut tag = 1u8;
    for (i, s) in spaces.iter().enumerate() {
        for j in 0..3 {
            let name = format!("f{i}_{j}");
            ents.push((i, fn_key(s, &name, tag), name));
            tag += 1;
        }
    }
    (spaces, ents)
}

fn chain(spaces: &[Key], i: usize) -> Vec<usize> {
    let mut out = vec![i];
    let mut cur = i;
    while let Parent::Unit(p) = spaces[cur].parent {
        cur = spaces.iter().position(|k| k.id() == p).unwrap();
        out.push(cur);
    }
    out
}

fn content(seed: u64) -> Content {
    let (spaces, ents) = universe();
    let mut r = Lcg(seed);
    let files = ["/s/a.h", "/s/b.h", "/s/c.cpp"];
    let mut c: Content = BTreeMap::new();
    for (si, key, name) in &ents {
        if r.below(3) == 0 {
            continue;
        }
        let f = files[r.below(3) as usize];
        let fm = c.entry(f.to_owned()).or_default();
        for &a in &chain(&spaces, *si) {
            fm.entry(spaces[a].id()).or_insert((spaces[a].clone(), false, vec![], vec![]));
        }
        let sp = fm.get_mut(&spaces[*si].id()).unwrap();
        sp.1 |= r.below(4) != 0;
        let e = Entry {
            key: key.id(),
            line: 1 + r.below(50),
            column: 1 + r.below(9),
            name: format!("{name}()"),
        };
        if r.below(4) == 0 { sp.3.push(e) } else { sp.2.push(e) }
    }
    c
}

fn make_list(file: &str, mut spaces: Vec<Space>) -> (Digest, OwnedList) {
    spaces.sort_by_key(|s| s.space.id());
    for sp in &mut spaces {
        sp.wide.sort_by_key(|e| e.key);
        sp.local.sort_by_key(|e| e.key);
    }
    let list = OwnedList { scheme: SCHEME, file: file.as_bytes().to_vec(), spaces };
    let id = slip_model::hash::content_digest(&list.to_bytes());
    (id, list)
}

/// Splits each file's content over 1..=3 blobs: every entry and every
/// `opened` flag lands in at least one blob (sometimes several); each blob
/// carries the parent chain of every space it holds.
fn split(c: &Content, seed: u64) -> Vec<(Digest, OwnedList)> {
    let mut r = Lcg(seed);
    let mut out = Vec::new();
    for (file, sps) in c {
        let n = 1 + r.below(3) as usize;
        let mut blobs: Vec<BTreeMap<Digest, Space>> = vec![BTreeMap::new(); n];
        let parent_of = |k: &Key| match k.parent {
            Parent::Unit(p) => Some(p),
            _ => None,
        };
        let put = |b: &mut BTreeMap<Digest, Space>, sid: Digest| {
            let mut cur = Some(sid);
            while let Some(s) = cur {
                let k = sps[&s].0.clone();
                cur = parent_of(&k);
                b.entry(s).or_insert(Space { space: k, opened: false, wide: vec![], local: vec![] });
            }
        };
        for (sid, (_, opened, wide, local)) in sps {
            let home = r.below(n as u64) as usize;
            put(&mut blobs[home], *sid);
            if *opened {
                let b = r.below(n as u64) as usize;
                put(&mut blobs[b], *sid);
                blobs[b].get_mut(sid).unwrap().opened = true;
            }
            for (is_local, list) in [(false, wide), (true, local)] {
                for e in list {
                    let mut targets = vec![r.below(n as u64) as usize];
                    if r.below(3) == 0 {
                        targets.push(r.below(n as u64) as usize);
                    }
                    for b in targets {
                        put(&mut blobs[b], *sid);
                        let sp = blobs[b].get_mut(sid).unwrap();
                        let v = if is_local { &mut sp.local } else { &mut sp.wide };
                        if !v.iter().any(|x| x.key == e.key) {
                            v.push(e.clone());
                        }
                    }
                }
            }
        }
        for b in blobs {
            if !b.is_empty() {
                out.push(make_list(file, b.into_values().collect()));
            }
        }
    }
    out
}

fn run_parallel(
    lists: &[(Digest, OwnedList)],
    rules: &RuleTable,
    amend: &Amend<'_>,
    parts: usize,
    seed: u64,
) -> Enumerated {
    let mut r = Lcg(seed);
    let assign: Vec<usize> = lists.iter().map(|_| r.below(parts as u64) as usize).collect();
    let mut sps: Vec<Spaces> = (0..parts).map(|_| Spaces::new()).collect();
    for (i, (id, l)) in lists.iter().enumerate() {
        sps[assign[i]].add(id, l).unwrap();
    }
    let mut it = sps.into_iter();
    let mut all = it.next().unwrap();
    for s in it {
        all.merge(s).unwrap();
    }
    let d = all.decide(rules, amend).unwrap();
    let mut sel: Vec<Selected> = (0..parts).map(|_| Selected::new()).collect();
    let assign2: Vec<usize> = lists.iter().map(|_| r.below(parts as u64) as usize).collect();
    for (i, (_, l)) in lists.iter().enumerate() {
        d.select(l, &mut sel[assign2[i]]);
    }
    d.finish(sel)
}

#[test]
fn zz_q5_function_of_the_set() {
    let (spaces, ents) = universe();
    let id = |i: usize| spaces[i].id();
    let tables = vec![
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap(),
        RuleTable::new(vec![
            relocate_ns(Parent::Root, "legacy", Parent::Root, "acme"),
            relocate_ns(Parent::Unit(id(1)), "x", Parent::Unit(id(4)), "x"),
        ])
        .unwrap(),
    ];
    let given = vec![ents[13].1.id(), id(6)];
    let given_local = vec![ExistingLocal { key: ents[10].1.id(), file: b"/s/b.h".to_vec() }];
    let members = vec![id(5)];
    let unlisted = vec![id(7), ents[16].1.id()];
    let amends = [
        Amend::default(),
        Amend { members_only: true, ..Amend::default() },
        Amend { given: &given, given_local: &given_local, ..Amend::default() },
        Amend { members: &members, unlisted: &unlisted, ..Amend::default() },
    ];
    let mut checked = 0;
    for seed in 1..40u64 {
        let c = content(seed);
        for rules in &tables {
            for amend in &amends {
                let base = run_parallel(&split(&c, 1000 + seed), rules, amend, 1, 0);
                for v in 0..6u64 {
                    let mut lists = split(&c, 7 * seed + v);
                    // Order and duplicates.
                    let mut r = Lcg(v + 99);
                    for i in (1..lists.len()).rev() {
                        let j = r.below(i as u64 + 1) as usize;
                        lists.swap(i, j);
                    }
                    if v % 2 == 1 && !lists.is_empty() {
                        let d = lists[r.below(lists.len() as u64) as usize].clone();
                        lists.push(d);
                    }
                    let parts = 1 + (v as usize % 4);
                    let got = run_parallel(&lists, rules, amend, parts, v);
                    assert_eq!(got.existing, base.existing, "seed {seed} v {v}");
                    assert_eq!(got.existing_local, base.existing_local, "seed {seed} v {v}");
                    assert_eq!(got.review, base.review, "seed {seed} v {v}");
                    assert_eq!(got.peak.spaces, base.peak.spaces);
                    assert_eq!(got.peak.entries, base.peak.entries);
                    assert_eq!(got.peak.entries, got.existing.len() + got.existing_local.len());
                    checked += 1;
                }
            }
        }
    }
    eprintln!("zz_q5: {checked} comparisons");
}

/// R-M2 probe: `unlisted acme::sub` must keep `acme::sub::a::b` (two levels down) out.
#[test]
fn zz_unlisted_two_levels_down() {
    let acme = ns(Parent::Root, "acme");
    let sub = ns(Parent::Unit(acme.id()), "sub");
    let a = ns(Parent::Unit(sub.id()), "a");
    let b = ns(Parent::Unit(a.id()), "b");
    let kf = fn_key(&b, "f", 1).id();
    let sp = |k: &Key, wide: Vec<Entry>| Space { space: k.clone(), opened: true, wide, local: vec![] };
    let l = make_list(
        "/s/h.h",
        vec![
            sp(&acme, vec![]),
            sp(&sub, vec![]),
            sp(&a, vec![]),
            sp(&b, vec![Entry { key: kf, line: 1, column: 1, name: "acme::sub::a::b::f()".into() }]),
        ],
    );
    let rules =
        RuleTable::new(vec![relocate_ns(Parent::Root, "legacy", Parent::Root, "acme")]).unwrap();
    let unlisted = vec![sub.id()];
    let got = run_parallel(&[l], &rules, &Amend { unlisted: &unlisted, ..Amend::default() }, 1, 0);
    assert!(!got.existing.contains(&b.id()) && !got.existing.contains(&kf), "{:?}", got.review);
    assert!(got.existing.is_empty(), "{:?}", got.review);
}
