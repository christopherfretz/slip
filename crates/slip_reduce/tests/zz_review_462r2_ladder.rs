//! Round-2 review probes for WP-462 (site ladders in reduce). Each test
//! states the rule it holds the reducer to: the coordinator's round-1
//! rulings (unit members start at their first write; a member with no write
//! is listed as unwritable; a reference never displaces a unit).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::edits::{Reason, Side};
use slip_reduce::ladder::{Base, Insertion, Piece, Proposal, Proposals, Range, Rung, Site};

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

/// An independent reference the pass starts at rung 0 (it still has a
/// reachable write after base) crosses a unit member: the reference is
/// dropped and listed, the unit keeps its writes, whatever the ranks.
#[test]
fn zz_r2_reference_started_at_zero_never_displaces_a_unit() {
    for rank in [0, 1, 5] {
        let (m1, m2, r) = (site(4, 8), site(20, 22), site(2, 6));
        let mut p = Proposals::default();
        p.add(offer(&m1, 3, b"decl", std::slice::from_ref(&m2)));
        p.add(offer(&m2, 3, b"name", &[]));
        p.add(offer(&r, rank, b"ref", &[]));
        // Base ranked first at the reference, so its write stays reachable.
        let mut ls =
            p.reduce(|s, _| Base { rank: if *s == r { 0 } else { u32::MAX }, start: *s == r });
        assert_eq!((ls.sites[&m1].number(), ls.sites[&m2].number()), (1, 1));
        assert_eq!(ls.sites[&r].number(), 0);
        assert_eq!(ls.dropped.get(&r), Some(&m1));
        assert!(!ls.advance(&r), "a dropped reference must not step onto its write");
    }
}

/// A unit that loses a crossing to a stronger unit releases its ranges
/// before references are reserved, so a reference that crosses only the
/// losing unit keeps its write (it is never dropped for a unit that is
/// itself undone).
#[test]
fn zz_r2_reference_is_reserved_after_unit_losers_release() {
    let (u1, u1b, u2, u2b, r) =
        (site(10, 20), site(60, 61), site(15, 30), site(70, 71), site(25, 40));
    let mut p = Proposals::default();
    p.add(offer(&u1, 1, b"a", std::slice::from_ref(&u1b)));
    p.add(offer(&u1b, 1, b"b", &[]));
    p.add(offer(&u2, 2, b"c", std::slice::from_ref(&u2b)));
    p.add(offer(&u2b, 2, b"d", &[]));
    p.add(offer(&r, 0, b"ref", &[]));
    let ls = p.reduce(terminal);
    assert_eq!(ls.dropped, BTreeMap::from([(u2.clone(), u1.clone())]));
    for (s, n) in [(&u1, 1), (&u1b, 1), (&u2, 0), (&u2b, 0), (&r, 1)] {
        assert_eq!(ls.sites[s].number(), n, "{s:?}");
    }
}

/// A unit member that is an insertion with no proposed write is listed as
/// unwritable (with its reason) and the whole unit starts at base; an
/// observation of a reason at a member that HAS a write changes nothing.
#[test]
fn zz_r2_insertion_member_without_write_is_unwritable_reason_on_written_member_is_not() {
    let ins =
        Site::Insert(Insertion { path: b"/t.h".to_vec(), at: 30, side: Side::Before, rank: 0 });
    let (a, b) = (site(1, 4), site(10, 12));
    let mut p = Proposals::default();
    p.tie([&a, &b, &ins]);
    p.add(offer(&a, 1, b"x", &[]));
    p.add(offer(&b, 1, b"y", &[]));
    p.observe(ins.clone(), &[key(2)], Reason::SpellRejected);
    let ls = p.reduce(|_, r| Base { rank: 0, start: r.contains(&Reason::SpellRejected) });
    assert_eq!(
        ls.unwritable,
        BTreeMap::from([(ins.clone(), BTreeSet::from([Reason::SpellRejected]))])
    );
    for s in [&a, &b, &ins] {
        assert_eq!(ls.sites[s].number(), 0);
    }

    let mut p = Proposals::default();
    p.tie([&a, &b]);
    p.add(offer(&a, 1, b"x", &[]));
    p.add(offer(&b, 1, b"y", &[]));
    p.observe(b.clone(), &[key(2)], Reason::SpellRejected);
    let ls = p.reduce(|_, r| Base { rank: 0, start: r.contains(&Reason::SpellRejected) });
    assert!(ls.unwritable.is_empty());
    assert_eq!((ls.sites[&a].number(), ls.sites[&b].number()), (1, 1));
}
