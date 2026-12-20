//! Review probes for WP-462 (site ladders in reduce). Each test states the
//! invariant it holds the reducer API to (design section 2.3, I3; section
//! 2.2 step 2). The `i3_` tests failed at round 1 (4dfd14c57) and pass at 35d579b6f.

use std::collections::BTreeSet;

use slip_model::Digest;
use slip_model::edits::{Reason, Side};
use slip_reduce::ladder::{
    Base, Insertion, Ladders, Piece, Proposal, Proposals, Range, Rung, Site,
};

fn key(id: u8) -> Digest {
    Digest([id; 32])
}
fn site(lo: u64, hi: u64) -> Site {
    Site::Range(Range { path: b"/t.h".to_vec(), lo, hi })
}
fn write(text: &[u8]) -> Rung {
    Rung::replace(vec![Piece::Literal(text.to_vec())])
}
fn offer(at: &Site, rank: u32, text: &[u8], unit: &[Site]) -> Proposal {
    Proposal {
        site: at.clone(),
        rungs: vec![(rank, write(text))],
        subjects: vec![key(1)],
        unit: unit.to_vec(),
    }
}
fn terminal(_: &Site, _: &BTreeSet<Reason>) -> Base {
    Base { rank: u32::MAX, start: false }
}

/// I3: one observer's plan-time refusal at ONE member of a unit (here
/// `spell_rejected`, which section 3.7 turns into "start at rung 0", the
/// same callback the PR's own fixture uses) must not take the whole unit
/// (a declaration's move) to rung 0 before any judge refutation. The
/// `base` callback is not told the site is a unit member, so the pass
/// cannot avoid it.
#[test]
fn zz_i3_member_start_at_zero_must_not_undo_the_unit() {
    let (a, b) = (site(1, 2), site(5, 6));
    let mut p = Proposals::default();
    p.add(offer(&a, 1, b"x", std::slice::from_ref(&b)));
    p.add(offer(&b, 1, b"y", &[]));
    p.observe(b.clone(), &[key(1)], Reason::SpellRejected);
    let ls = p.reduce(|_, r| Base { rank: u32::MAX, start: r.contains(&Reason::SpellRejected) });
    assert_eq!(ls.sites[&a].number(), 1, "unit member a was taken to rung 0 by a refusal at b");
}

/// I3, same path without any reason: the pass ranks base first at ONE
/// member (rank 0 below that member's write); every member goes to rung 0.
#[test]
fn zz_i3_member_base_ranked_first_must_not_undo_the_unit() {
    let (a, b) = (site(1, 2), site(5, 6));
    let mut p = Proposals::default();
    p.add(offer(&a, 1, b"x", std::slice::from_ref(&b)));
    p.add(offer(&b, 1, b"y", &[]));
    let ls = p.reduce(|s, _| Base { rank: if *s == b { 0 } else { u32::MAX }, start: false });
    assert_eq!(ls.sites[&a].number(), 1, "unit member a was taken to rung 0 by base's rank at b");
}

/// I3 under geometry: an independent site (a reference, absorbed at rung 0
/// by the bridge) crossing one member of a unit. At equal rank (`add_shard`
/// gives every claim of a shard one rank) the tie is broken by byte offset,
/// so whether the unit is undone depends on where the reference starts.
#[test]
fn zz_i3_crossing_independent_site_must_not_undo_a_unit() {
    let run = |independent: Site| {
        let (m1, m2) = (site(4, 8), site(20, 22));
        let mut p = Proposals::default();
        p.add(offer(&m1, 1, b"decl", std::slice::from_ref(&m2)));
        p.add(offer(&m2, 1, b"name", &[]));
        p.add(offer(&independent, 1, b"ref", &[]));
        let ls = p.reduce(terminal);
        (ls.sites[&m1].number(), ls.sites[&m2].number(), ls.sites[&independent].number())
    };
    // The reference starts after the member: the reference is dropped.
    assert_eq!(run(site(6, 10)), (1, 1, 0));
    // The reference starts before the member: the unit is undone.
    assert_eq!(run(site(2, 6)), (1, 1, 0), "the unit was undone for an independent site");
}

type Observer = Box<dyn Fn(&mut Proposals)>;

fn all_permutations(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut out = Vec::new();
    for p in all_permutations(n - 1) {
        for i in 0..=p.len() {
            let mut q = p.clone();
            q.insert(i, n - 1);
            out.push(q);
        }
    }
    out
}

/// Determinism: units, crossings, observations, insertions and distinct
/// writes from six observers, in all 720 orders, give equal `Ladders`.
#[test]
fn zz_every_observer_order_gives_the_same_ladders() {
    let ins =
        Site::Insert(Insertion { path: b"/t.h".to_vec(), at: 30, side: Side::Before, rank: 0 });
    let observers: Vec<Observer> = vec![
        Box::new(|p| p.add(offer(&site(1, 4), 2, b"a", &[site(9, 12)]))),
        Box::new(|p| p.add(offer(&site(9, 12), 3, b"b", &[site(40, 41)]))),
        Box::new(|p| {
            p.add(offer(&site(10, 14), 2, b"c", &[]));
            p.add(offer(&site(2, 5), 1, b"d", &[]));
        }),
        Box::new(|p| p.observe(site(40, 41), &[key(7)], Reason::TagDeclares)),
        Box::new(move |p| {
            p.add(Proposal {
                site: ins.clone(),
                rungs: vec![(1, write(b"::")), (0, write(b"::x"))],
                subjects: vec![key(2)],
                unit: vec![site(50, 51)],
            });
            p.add(offer(&site(40, 41), 1, b"e", &[]));
        }),
        Box::new(|p| {
            p.add(offer(&site(50, 51), 4, b"f", &[]));
            p.add(offer(&site(10, 14), 1, b"g", &[]));
            p.add(offer(&site(1, 4), 0, b"a", &[]));
        }),
    ];
    let run = |order: &[usize]| -> Ladders {
        let mut p = Proposals::default();
        for &i in order {
            observers[i](&mut p);
        }
        p.reduce(|_, r| Base { rank: 3, start: r.contains(&Reason::TagDeclares) })
    };
    let reference = run(&[0, 1, 2, 3, 4, 5]);
    let mut n = 0;
    for order in all_permutations(6) {
        assert_eq!(run(&order), reference, "order {order:?}");
        n += 1;
    }
    assert_eq!(n, 720);
}

/// Rung order and numbering: base before a deletion at equal rank and
/// numbered 0; bytes before a copy; lowest rank of a repeated write wins.
#[test]
fn zz_rung_order_base_deletion_copy_and_min_rank() {
    let s = site(1, 5);
    let copy = Rung::replace(vec![Piece::Copy(Range { path: b"/t.h".to_vec(), lo: 7, hi: 8 })]);
    let mut p = Proposals::default();
    p.add(Proposal {
        site: s.clone(),
        rungs: vec![(2, Rung::replace(vec![])), (2, copy.clone()), (9, write(b"q"))],
        subjects: vec![],
        unit: vec![],
    });
    p.add(offer(&s, 2, b"q", &[]));
    p.add(offer(&s, 2, b"\xff", &[]));
    let mut ls = p.reduce(|_, _| Base { rank: 2, start: false });
    let got: Vec<_> = ls.sites[&s].rungs().iter().map(|(r, x)| (*r, x.clone())).collect();
    assert_eq!(
        got,
        vec![
            (2, Rung::Base),
            (2, Rung::replace(vec![])),
            (2, write(b"q")),
            (2, write(b"\xff")),
            (2, copy)
        ]
    );
    assert_eq!(ls.sites[&s].number(), 0);
    assert!(ls.advance(&s));
    assert_eq!(ls.sites[&s].number(), 1);
}

/// Step-back by site: advancing or undoing one independent site leaves
/// every other ladder (units included) exactly as it was.
#[test]
fn zz_step_back_changes_no_other_site() {
    let mut p = Proposals::default();
    p.add(offer(&site(1, 2), 1, b"x", &[site(3, 4)]));
    p.add(offer(&site(3, 4), 1, b"y", &[]));
    for (lo, t) in [(10u64, b"a"), (10, b"b"), (20, b"c")] {
        p.add(offer(&site(lo, lo + 1), 1, t, &[]));
    }
    let before = p.reduce(terminal);
    let mut ls = before.clone();
    assert!(ls.advance(&site(10, 11)));
    ls.undo(&site(20, 21));
    for (s, l) in &ls.sites {
        if *s != site(10, 11) && *s != site(20, 21) {
            assert_eq!(l, &before.sites[s]);
        }
    }
    assert!(!ls.advance(&site(1, 2)), "a unit member steps alone");
}

/// A dropped site cannot advance onto a write after a mid-ladder base.
#[test]
fn zz_dropped_site_never_reaches_a_write() {
    let mut p = Proposals::default();
    p.add(offer(&site(1, 5), 1, b"win", &[]));
    p.add(offer(&site(3, 8), 5, b"lose", &[]));
    let mut ls = p.reduce(|_, _| Base { rank: 0, start: false });
    assert!(ls.dropped.contains_key(&site(3, 8)));
    assert_eq!(ls.sites[&site(3, 8)].number(), 0);
    assert!(!ls.advance(&site(3, 8)));
}

/// Nested ranges that share an end never cross (spec: "Touching or nested
/// ranges do not cross"), in either reservation order.
#[test]
fn zz_nested_ranges_sharing_an_end_are_both_kept() {
    for (outer, inner) in [(1u32, 2u32), (2, 1)] {
        let mut p = Proposals::default();
        p.add(offer(&site(1, 8), outer, b"outer", &[]));
        p.add(offer(&site(4, 8), inner, b"inner", &[]));
        p.add(offer(&site(1, 3), 3, b"head", &[]));
        let ls = p.reduce(terminal);
        assert!(ls.dropped.is_empty(), "{:?}", ls.dropped);
        for s in [site(1, 8), site(4, 8), site(1, 3)] {
            assert_eq!(ls.sites[&s].number(), 1);
        }
    }
}

/// Two units crossing: a unit competes at its WEAKEST member rank, so the
/// unit with ranks {1, 5} loses to the unit with ranks {3, 3}.
#[test]
fn zz_unit_competes_at_its_weakest_rank() {
    let mut p = Proposals::default();
    p.add(offer(&site(1, 5), 1, b"u1a", &[site(30, 31)]));
    p.add(offer(&site(30, 31), 5, b"u1b", &[]));
    p.add(offer(&site(3, 8), 3, b"u2a", &[site(40, 41)]));
    p.add(offer(&site(40, 41), 3, b"u2b", &[]));
    let ls = p.reduce(terminal);
    assert_eq!(ls.dropped.keys().collect::<Vec<_>>(), vec![&site(1, 5)]);
    assert_eq!(ls.sites[&site(30, 31)].number(), 0);
    assert_eq!(ls.sites[&site(40, 41)].number(), 1);
}
