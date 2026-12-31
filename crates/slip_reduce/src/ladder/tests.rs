//! WP-462, spec/landed/edits/WP-462.md. Fixture inputs are the edit
//! sections after shard validation, with observer-local indices.

use super::*;
use slip_model::FileRef;
use slip_model::edits::{Claim, InsertClaim, Piece as Local, Place, SCHEME, Side, tiers};

fn key(id: u8) -> Digest {
    Digest([id; 32])
}
fn site(lo: u64, hi: u64) -> Site {
    Site::Range(Range { path: b"/t.h".to_vec(), lo, hi })
}
fn write(text: &[u8]) -> Rung {
    Rung::replace(vec![Piece::Literal(text.to_vec())])
}
fn offer(at: &Site, rank: u32, text: &[u8], subject: u8) -> Proposal {
    Proposal {
        site: at.clone(),
        rungs: vec![(rank, write(text))],
        subjects: vec![key(subject)],
        unit: vec![],
    }
}
fn terminal(_: &Site, _: &BTreeSet<Reason>) -> Base {
    Base { rank: u32::MAX, start: false }
}
fn reader() -> Edits {
    Edits {
        scheme: SCHEME,
        transform: key(1),
        failure: None,
        files: vec![FileRef { path: b"/t.h".to_vec(), size: 100, content: key(2) }],
        subjects: vec![],
        links: vec![],
        claims: vec![],
        groups: vec![],
        reports: vec![],
        changed: vec![],
        renamed: vec![],
        instances: vec![],
        insertions: vec![],
        insert_groups: vec![],
        free_in: None,
    }
}
fn claim(lo: u64, hi: u64, stance: Stance, reason: Reason) -> Claim {
    Claim {
        file: 0,
        lo,
        hi,
        stance,
        reason,
        pieces: vec![],
        subjects: vec![key(3)],
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    }
}

#[test]
fn wp462_disagreement_is_rank_then_bytes_in_every_observer_order() {
    let s = site(1, 2);
    let run = |order: [usize; 3]| {
        let mut proposals = Proposals::default();
        for i in order {
            let mut p = offer(&s, 4, b"z", 1);
            match i {
                0 => p.rungs.push((1, write(b"z"))),
                1 => {
                    p.subjects = vec![key(2)];
                    p.rungs.push((
                        1,
                        Rung::replace(vec![Piece::Spelled { key: key(2), text: b"a".to_vec() }]),
                    ));
                }
                _ => {
                    proposals.observe(s.clone(), &[key(4)], Reason::UsesDisagree);
                    p.rungs = vec![(2, write(b"A"))];
                }
            }
            proposals.add(p);
        }
        proposals.reduce(terminal)
    };
    let reference = run([0, 1, 2]);
    for order in [[0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut ls = run(order);
        assert_eq!(ls, reference);
        assert_eq!(*ls.sites[&s].subjects, BTreeSet::from([key(1), key(2), key(4)]));
        assert_eq!(ls.sites[&s].rungs().len(), 4);
        assert_eq!(
            ls.sites[&s].chosen(),
            &Rung::replace(vec![Piece::Spelled { key: key(2), text: b"a".to_vec() }])
        );
        for expected in [write(b"z"), write(b"A"), Rung::Base] {
            assert!(ls.advance(&s));
            assert_eq!(ls.sites[&s].chosen(), &expected);
        }
        assert!(!ls.advance(&s));
    }
}

#[test]
fn wp462_pass_can_rank_zero_in_the_middle_and_continue_after_it() {
    let s = site(1, 3);
    let mut p = Proposals::default();
    p.add(offer(&s, 1, b"x", 1));
    p.add(offer(&s, 3, b"::acme::x", 1));
    let mut ls = p.reduce(|_, _| Base { rank: 2, start: false });
    assert_eq!(ls.sites[&s].number(), 1);
    assert!(ls.advance(&s));
    assert_eq!(ls.sites[&s].number(), 0);
    assert!(ls.advance(&s));
    assert_eq!(ls.sites[&s].number(), 2);
    assert_eq!(ls.sites[&s].chosen(), &write(b"::acme::x"));
    assert!(!ls.advance(&s));
    ls.undo(&s);
    assert_eq!(ls.sites[&s].chosen(), &Rung::Base);
}

#[test]
fn wp462_no_site_outcome_seeds_a_pin_or_veto() {
    let mut e = reader();
    let reasons = [
        Reason::ShadowDeclined,
        Reason::LinkageIdentity,
        Reason::SpellRejected,
        Reason::TagDeclares,
        Reason::StayNotHonoured,
        Reason::UsesDisagree,
        Reason::Pasted,
        Reason::FoundSplit,
        Reason::UnnamedView,
        Reason::ViewSplit,
    ];
    for (i, &reason) in reasons.iter().enumerate() {
        e.claims.push(claim(i as u64, i as u64 + 1, Stance::Refuse, reason));
    }
    let mut p = Proposals::default();
    p.extend(&e, 1);
    p.add(offer(&site(2, 3), 1, b"declined", 3));
    p.add(offer(&site(5, 6), 1, b"one", 3));
    p.add(offer(&site(5, 6), 1, b"two", 3));
    let mut ls =
        p.reduce(|_, reasons| Base { rank: 9, start: reasons.contains(&Reason::SpellRejected) });
    assert_eq!(ls.sites.len(), reasons.len());
    assert!(ls.dropped.is_empty());
    assert_eq!(ls.sites[&site(5, 6)].chosen(), &write(b"one"));
    assert!(ls.advance(&site(5, 6)));
    assert_eq!(ls.sites[&site(5, 6)].chosen(), &write(b"two"));
    assert!(ls.advance(&site(5, 6)));
    for (i, reason) in reasons.into_iter().enumerate() {
        let at = site(i as u64, i as u64 + 1);
        assert_eq!(ls.sites[&at].reasons, BTreeSet::from([reason]));
        assert_eq!(ls.sites[&at].number(), 0);
        assert!(!ls.advance(&at));
    }
}

#[test]
fn wp462_contested_keep_and_outer_keep_are_silent_and_copies_rebase() {
    let mut p = Proposals::default();
    let mut e = reader();
    e.claims =
        vec![claim(1, 15, Stance::Keep, Reason::None), claim(2, 7, Stance::Keep, Reason::None)];
    p.extend(&e, 1);
    let mut c = claim(2, 7, Stance::Replace, Reason::None);
    c.pieces.push(Local::Copy(Place { file: 0, lo: 3, hi: 4 }));
    e.claims = vec![c];
    p.extend(&e, 1);
    e.files.insert(0, FileRef { path: b"/s.h".to_vec(), size: 100, content: key(8) });
    e.claims[0].file = 1;
    e.claims[0].pieces = vec![Local::Copy(Place { file: 1, lo: 3, hi: 4 })];
    p.extend(&e, 1);
    let ls = p.reduce(terminal);
    assert_eq!(ls.sites.len(), 1);
    assert_eq!(ls.sites[&site(2, 7)].rungs().len(), 2);
    assert_eq!(ls.sites[&site(2, 7)].number(), 1);
}

#[test]
fn wp462_units_join_on_shared_site_even_with_different_text() {
    let mut a = reader();
    for lo in [1, 3] {
        let mut c = claim(lo, lo + 1, Stance::Replace, Reason::None);
        c.pieces.push(Local::Literal(b"x".to_vec()));
        a.claims.push(c);
    }
    a.groups.push(vec![0, 1]);
    let mut b = reader();
    b.claims.push(a.claims[1].clone());
    b.claims[0].pieces = vec![Local::Literal(b"y".to_vec())];
    let token = TokenRange { lo: 6, hi: 7 };
    b.insertions.push(InsertClaim {
        file: 0,
        at: 6,
        side: Side::Before,
        rank: 1,
        stance: InsertStance::Insert,
        token: Some(token),
        pieces: vec![Local::Literal(b"::".to_vec())],
        subjects: vec![key(3)],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    });
    b.insert_groups.push(vec![GroupMember::Replace(0), GroupMember::Insert(0)]);
    let run = |first, second| {
        let mut p = Proposals::default();
        p.extend(first, 1);
        p.extend(second, 1);
        p.add(offer(&site(9, 10), 1, b"independent", 3));
        p.reduce(terminal)
    };
    let mut ls = run(&a, &b);
    assert_eq!(ls, run(&b, &a));
    assert_eq!(ls.units.len(), 1);
    let insert =
        Site::Insert(Insertion { path: b"/t.h".to_vec(), at: 6, side: Side::Before, rank: 1 });
    assert!(matches!(ls.sites[&insert].chosen(),Rung::Write {token:Some(t),..} if *t==token));
    assert!(!ls.advance(&site(3, 4)));
    ls.undo(&insert);
    for s in [site(1, 2), site(3, 4), insert] {
        assert_eq!(ls.sites[&s].number(), 0);
    }
    assert_eq!(ls.sites[&site(9, 10)].number(), 1);
}

#[test]
fn wp462_crossing_drops_only_the_lower_ranked_group_and_releases_its_ranges() {
    let mut p = Proposals::default();
    let mut grouped = offer(&site(1, 4), 2, b"a", 1);
    grouped.unit.push(site(9, 12));
    p.add(grouped);
    p.tie([&site(10, 14), &site(14, 16)]);
    for (lo, hi, priority) in [(9, 12, 2), (10, 14, 1), (2, 5, 3), (10, 13, 3), (14, 16, 1)] {
        p.add(offer(&site(lo, hi), priority, b"y", 1));
    }
    let ls = p.reduce(terminal);
    assert_eq!(ls.dropped, BTreeMap::from([(site(9, 12), site(10, 14))]));
    for at in [site(1, 4), site(9, 12)] {
        assert_eq!(ls.sites[&at].number(), 0);
    }
    for at in [site(10, 14), site(10, 13), site(2, 5), site(14, 16)] {
        assert_eq!(ls.sites[&at].number(), 1);
    }
}

/// Of two offers with one start the wider is written, in either order of the readers. An offer
/// with another start, one in a unit, and one beside a wider one that copies stay.
#[test]
fn wp1034_a_qualifier_gives_way_to_the_whole_name() {
    let whole = |copies: bool| {
        let mut whole = offer(&site(1, 9), 0, b"::a::b", 1);
        if copies {
            let copy = Range { path: b"/t.h".to_vec(), lo: 1, hi: 4 };
            whole.rungs = vec![(0, Rung::replace(vec![Piece::Copy(copy)]))];
        }
        whole
    };
    let qualifier = || offer(&site(1, 4), 0, b"::a", 2);
    for (swap, copies, unit) in
        [(false, false, false), (true, false, false), (false, true, false), (false, false, true)]
    {
        let mut p = Proposals::default();
        let mut offers = [whole(copies), qualifier()];
        if swap {
            offers.reverse();
        }
        for offer in offers {
            p.add(offer);
        }
        p.add(offer(&site(6, 8), 0, b"c", 3));
        if unit {
            p.tie([&site(1, 4), &site(20, 21)]);
            p.add(offer(&site(20, 21), 0, b"d", 4));
        }
        p.join_qualifiers();
        let ls = p.reduce(terminal);
        let written = |lo, hi| ls.sites[&site(lo, hi)].chosen() != &Rung::Base;
        assert!(written(1, 9) && written(6, 8), "{swap} {copies} {unit}");
        assert_eq!(written(1, 4), copies || unit, "{swap} {copies} {unit}");
    }
}

/// A wider range that a reader only observes has no write, so it is no whole name that the
/// qualifier gives way to.
#[test]
fn wp1034_a_wider_place_without_a_write_takes_no_place() {
    let mut p = Proposals::default();
    p.add(offer(&site(1, 4), 0, b"::a", 1));
    p.observe(site(1, 9), &[key(2)], Reason::None);
    p.join_qualifiers();
    let ls = p.reduce(terminal);
    assert_ne!(ls.sites[&site(1, 4)].chosen(), &Rung::Base);
}

#[test]
fn wp462_unit_starts_at_first_write_despite_base_rank_or_start_request() {
    let (a, b) = (site(1, 2), site(5, 6));
    for rejected in [true, false] {
        let mut p = Proposals::default();
        let mut x = offer(&a, 1, b"x", 1);
        x.unit.push(b.clone());
        p.add(x);
        p.add(offer(&b, 1, b"y", 1));
        if rejected {
            p.observe(b.clone(), &[key(1)], Reason::SpellRejected);
        }
        let ls = p.reduce(|s, r| Base {
            rank: if !rejected && s == &b { 0 } else { u32::MAX },
            start: r.contains(&Reason::SpellRejected),
        });
        assert_eq!(ls.sites[&a].number(), 1);
        assert_eq!(ls.sites[&b].number(), 1);
        assert!(ls.unwritable.is_empty());
    }
}

#[test]
fn wp462_missing_writes_list_every_physical_cause_and_release_the_unit() {
    let (a, b, c) = (site(1, 4), site(5, 6), site(7, 8));
    let mut p = Proposals::default();
    p.tie([&a, &b]);
    p.tie([&b, &c]);
    p.add(offer(&a, 1, b"x", 1));
    p.observe(b.clone(), &[key(1)], Reason::SpellRejected);
    p.add(offer(&site(2, 5), 2, b"ref", 2));
    let ls = p.reduce(terminal);
    assert_eq!(
        ls.unwritable,
        BTreeMap::from([
            (b.clone(), BTreeSet::from([Reason::SpellRejected])),
            (c.clone(), BTreeSet::new())
        ])
    );
    for s in [a, b, c] {
        assert_eq!(ls.sites[&s].number(), 0);
    }
    assert_eq!(ls.sites[&site(2, 5)].number(), 1);
    assert!(ls.dropped.is_empty());
}

#[test]
fn wp462_crossing_reference_never_displaces_a_unit() {
    for independent in [site(2, 6), site(6, 10)] {
        for rank in [0, 1, 2] {
            let (a, b) = (site(4, 8), site(20, 22));
            let mut p = Proposals::default();
            p.tie([&a, &b]);
            p.add(offer(&a, 1, b"decl", 1));
            p.add(offer(&b, 1, b"name", 1));
            p.add(offer(&independent, rank, b"ref", 1));
            let mut ls = p.reduce(terminal);
            assert_eq!(ls.sites[&a].number(), 1);
            assert_eq!(ls.sites[&b].number(), 1);
            assert_eq!(ls.sites[&independent].number(), 0);
            assert_eq!(ls.dropped[&independent], a);
            assert!(!ls.advance(&independent));
        }
    }
}

#[test]
fn wp462_crossings_within_each_class_use_weakest_rank_then_least_site() {
    let (a, b, c, d) = (site(1, 5), site(30, 31), site(3, 8), site(40, 41));
    for grouped in [false, true] {
        for rank in [3, 5] {
            let mut proposals = Proposals::default();
            proposals.add(offer(&c, 3, b"c", 1));
            proposals.add(offer(&a, if grouped { 1 } else { rank }, b"a", 1));
            if grouped {
                proposals.tie([&a, &b]);
                proposals.tie([&c, &d]);
                proposals.add(offer(&b, rank, b"b", 1));
                proposals.add(offer(&d, 3, b"d", 1));
            }
            let ls = proposals.reduce(terminal);
            let (winner, loser) = if rank == 3 { (&a, &c) } else { (&c, &a) };
            assert_eq!(ls.dropped[loser], *winner);
            assert_eq!(ls.sites[winner].number(), 1);
            assert_eq!(ls.sites[loser].number(), 0);
            if grouped {
                assert_eq!(ls.sites[&b].number(), ls.sites[&a].number());
                assert_eq!(ls.sites[&d].number(), ls.sites[&c].number());
            }
        }
    }
}

#[test]
fn wp462_nested_ranges_sharing_an_end_are_both_kept() {
    for (outer, inner) in [(1u32, 2u32), (2, 1)] {
        let mut p = Proposals::default();
        p.add(offer(&site(1, 8), outer, b"outer", 1));
        p.add(offer(&site(4, 8), inner, b"inner", 1));
        p.add(offer(&site(1, 3), 3, b"head", 1));
        let ls = p.reduce(terminal);
        assert!(ls.dropped.is_empty(), "{:?}", ls.dropped);
        for s in [site(1, 8), site(4, 8), site(1, 3)] {
            assert_eq!(ls.sites[&s].number(), 1);
        }
    }
}

#[test]
fn wp468_join_only_complete_ranges_in_the_same_replacement_list() {
    let mut proposals = Proposals::default();
    let extent = Range { path: b"/t.h".to_vec(), lo: 15, hi: 60 };
    let definition = site(22, 28);
    let first = site(15, 20);
    let last = site(56, 60);
    let comparison = Range { path: extent.path.clone(), lo: 34, hi: 40 };
    let excluded =
        [site(14, 16), site(58, 61), Site::Range(Range { path: b"/u.h".to_vec(), lo: 34, hi: 40 })];
    for at in [&definition, &first, &last].into_iter().chain(&excluded) {
        proposals.add(offer(at, 0, b"acme", 1));
        proposals.observe(at.clone(), &[], Reason::MacroBody);
    }
    let name = Site::Range(comparison.clone());
    proposals.observe(name.clone(), &[], Reason::MacroBody);
    assert_eq!(proposals.join_body(&definition, &extent), [comparison]);
    let result = proposals.reduce(terminal);
    let unit = result.sites[&definition].unit.unwrap();
    assert_eq!(result.units[&unit], [first.clone(), definition.clone(), last.clone()]);
    for at in [first, last, name] {
        assert!(result.sites[&at].reasons.is_empty());
    }
    assert!(result.sites[&definition].reasons.contains(&Reason::MacroBody));
    for at in excluded {
        assert!(result.sites[&at].unit.is_none());
        assert!(result.sites[&at].reasons.contains(&Reason::MacroBody));
    }
}

#[test]
fn wp513_joined_refusal_preserves_the_stringized_argument_record() {
    use crate::outcome::{Outcome, chosen_range};
    use crate::records::{ClaimVal, Sample};
    use slip_model::edits::{MacroSite, OFFERED_NOTE};

    let at = site(10, 19);
    let mut proposals = Proposals::default();
    proposals.add(offer(&at, 1, b"::acme::KnownBits", 1));
    let ladders = proposals.reduce(terminal);
    let invocation = MacroSite { name_start: 0, name: b"CHECK".to_vec() };
    let claim = ClaimVal {
        subjects: vec![key(1)],
        tiers: tiers::T1,
        macro_site: Some(invocation.clone()),
        reason: Reason::SpellRejected,
        notes: vec![b"stringized CHECK".to_vec()],
        votes: 1,
        sample: Sample::one(0),
        single: Sample::one(0),
        pins: None,
        vocab: true,
    };
    let choose = |row| chosen_range(ladders.sites.get(&at), vec![(Stance::Refuse, vec![], row)]);
    let mut joined = claim.clone();
    joined.join(&ClaimVal {
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        sample: Sample::one(1),
        single: Sample::one(1),
        ..claim.clone()
    });
    let Outcome::Live { val, .. } = choose(joined).unwrap().outcome else { panic!() };
    assert_eq!(val.tiers, tiers::T0 | tiers::T1);
    assert_eq!(val.macro_site, Some(invocation));
    assert_eq!(val.votes, 2);
    // WP-885: so does an argument offered for its unanswered lookup, and no other.
    let offered = ClaimVal { notes: vec![OFFERED_NOTE.to_vec()], ..claim.clone() };
    let Outcome::Live { val, .. } = choose(offered.clone()).unwrap().outcome else { panic!() };
    assert_eq!((val.tiers, val.reason), (tiers::T1, Reason::None));
    for row in [claim.clone(), offered] {
        assert!(choose(ClaimVal { tiers: tiers::T2, ..row }).is_err());
    }
    assert!(choose(ClaimVal { notes: vec![], ..claim }).is_err());
}

/// A write proposed before may be taken again at a site of its own. A member
/// of an atomic group and a dropped site stay where they are.
#[test]
fn wp584_retry_moves_no_member_of_a_group_and_no_dropped_site() {
    let mut p = Proposals::default();
    let mut grouped = offer(&site(1, 4), 2, b"a", 1);
    grouped.unit.push(site(9, 12));
    p.add(grouped);
    for (lo, hi, rank) in [(9, 12, 2), (10, 14, 1), (20, 21, 1)] {
        p.add(offer(&site(lo, hi), rank, b"y", 1));
    }
    p.add(offer(&site(20, 21), 2, b"z", 1));
    p.tie([&site(10, 14), &site(30, 31)]);
    p.add(offer(&site(30, 31), 1, b"y", 1));
    for (lo, hi, rank) in [(40, 44, 1), (42, 46, 3)] {
        p.add(offer(&site(lo, hi), rank, b"y", 1));
        p.add(offer(&site(lo, hi), rank + 1, b"z", 1));
    }
    let mut ls = p.reduce(terminal);
    // The first is a member of a group, the second stands alone.
    let dropped = [site(9, 12), site(42, 46)];
    assert!(dropped.iter().all(|at| ls.dropped.contains_key(at)), "{:?}", ls.dropped);
    assert_eq!(dropped.each_ref().map(|at| ls.sites[at].unit.is_some()), [true, false]);

    let alone = site(20, 21);
    assert!(ls.retry(&alone, &write(b"z")));
    assert_eq!(*ls.sites[&alone].chosen(), write(b"z"));
    assert!(ls.retry(&alone, &write(b"y")));
    assert_eq!(*ls.sites[&alone].chosen(), write(b"y"));
    assert!(!ls.retry(&alone, &write(b"not offered")));

    for at in [site(10, 14)].into_iter().chain(dropped) {
        let chosen = ls.sites[&at].chosen().clone();
        let other = ls.sites[&at].rungs().iter().map(|(_, r)| r).find(|r| **r != chosen);
        let other = other.expect("a second spelling").clone();
        assert!(ls.retry(&at, &chosen));
        assert!(!ls.retry(&at, &other));
        assert_eq!(*ls.sites[&at].chosen(), chosen);
    }
}

// The judged search steps an argument from its claim's spelling to a later
// one. The map wrote a record for the first alone, and that record names the
// invocation and tier of the one written range.
#[test]
fn wp603_a_second_spelling_of_an_argument_inherits_the_record_of_the_first() {
    use crate::outcome::{Outcome, chosen_range};
    use crate::records::{ClaimVal, Sample};
    use slip_model::edits::MacroSite;

    let at = site(10, 19);
    let mut proposals = Proposals::default();
    proposals.add(offer(&at, 1, b"acme::pick", 1));
    proposals.add(offer(&at, 3, b"::acme::pick", 1));
    let mut ladders = proposals.reduce(terminal);
    let invocation = MacroSite { name_start: 0, name: b"CHECK".to_vec() };
    let row = |tiers| ClaimVal {
        subjects: vec![key(1)],
        tiers,
        macro_site: Some(invocation.clone()),
        reason: Reason::None,
        notes: vec![],
        votes: 1,
        sample: Sample::one(0),
        single: Sample::one(0),
        pins: None,
        vocab: true,
    };
    let choose = |ladders: &Ladders, stance, tiers| {
        let written = vec![Piece::Literal(b"acme::pick".to_vec())];
        chosen_range(ladders.sites.get(&at), vec![(stance, written, row(tiers))])
    };
    for (number, spelling) in [(1, &b"acme::pick"[..]), (2, b"::acme::pick")] {
        while ladders.sites[&at].number() < number {
            assert!(ladders.advance(&at));
        }
        for seen in [tiers::T1, tiers::T0 | tiers::T1] {
            let out = choose(&ladders, Stance::Replace, seen).unwrap();
            let Outcome::Live { pieces, val } = out.outcome else { panic!() };
            assert_eq!(pieces, [Piece::Literal(spelling.to_vec())]);
            assert_eq!((val.tiers, val.macro_site), (seen, Some(invocation.clone())));
        }
    }
    // No other record vouches for a spelling the map did not write.
    assert_eq!(ladders.sites[&at].number(), 2);
    assert!(choose(&ladders, Stance::Replace, tiers::T2).is_err());
    assert!(choose(&ladders, Stance::Refuse, tiers::T1).is_err());
    assert!(choose(&ladders, Stance::Keep, tiers::T1).is_err());
}

#[test]
fn wp610_equal_texts_are_one_rung_only_for_one_token_and_the_same_copies() {
    let at = site(10, 19);
    let count = |a: Rung, b: Rung| {
        let mut proposals = Proposals::default();
        for (rank, rung) in [(1, a), (2, b)] {
            let mut p = offer(&at, rank, b"", 1);
            p.rungs = vec![(rank, rung)];
            proposals.add(p);
        }
        proposals.reduce(terminal).sites[&at].rungs.len()
    };
    let spelled = |id| Rung::replace(vec![Piece::Spelled { key: key(id), text: b"a::f".to_vec() }]);
    // The count has the original spelling too.
    assert_eq!(count(spelled(1), spelled(2)), 2);
    let insert = |lo| {
        let token = Some(TokenRange { lo, hi: lo + 1 });
        let Rung::Write { pieces, .. } = write(b"a::") else { panic!() };
        Rung::Write { token, pieces }
    };
    assert_eq!(count(insert(12), insert(12)), 2);
    assert_eq!(count(insert(12), insert(13)), 3);
    let copy =
        |lo| Rung::replace(vec![Piece::Copy(Range { path: b"/t.h".to_vec(), lo, hi: lo + 1 })]);
    assert_eq!(count(copy(11), copy(12)), 3);
}

/// WP-1055. Equal texts that name two entities are one rung. It names none where a
/// reader is judged by what it does, and else the first, from which verify starts.
#[test]
fn wp1055_a_text_of_two_entities_names_none_only_where_the_outcome_decides() {
    let at = site(10, 19);
    let kept = |by_outcome: bool, offers: &[Vec<Piece>]| {
        let mut proposals = Proposals::default();
        if by_outcome {
            proposals.judge_by_outcome();
        }
        for (rank, pieces) in (1..).zip(offers) {
            let mut p = offer(&at, rank, b"", 1);
            p.rungs = vec![(rank, Rung::replace(pieces.clone()))];
            proposals.add(p);
        }
        let mut rungs = proposals.reduce(terminal).sites[&at].rungs.to_vec();
        // The original spelling is the last one.
        assert_eq!(rungs.pop().unwrap().1, Rung::Base);
        assert_eq!(rungs.len(), 1);
        let (_, Rung::Write { pieces, .. }) = rungs.remove(0) else { panic!() };
        pieces
    };
    let spelled = |id| vec![Piece::Spelled { key: key(id), text: b"::a::f".to_vec() }];
    let unnamed = vec![
        Piece::Literal(b"::a::".to_vec()),
        Piece::Identifier { text: b"f".to_vec(), key: None },
    ];
    for (offers, by_outcome, by_names) in [
        ([spelled(1), spelled(1)], spelled(1), spelled(1)),
        ([spelled(1), spelled(2)], unnamed.clone(), spelled(1)),
        ([spelled(2), spelled(1)], unnamed.clone(), spelled(2)),
        ([spelled(1), unnamed.clone()], unnamed.clone(), spelled(1)),
        ([unnamed.clone(), spelled(1)], unnamed.clone(), spelled(1)),
    ] {
        assert_eq!(kept(true, &offers), by_outcome, "{offers:?}");
        assert_eq!(kept(false, &offers), by_names, "{offers:?}");
    }
    let three = [spelled(1), spelled(2), spelled(1)];
    assert_eq!(kept(true, &three), unnamed);
}

fn late(at: &Site, rungs: &[(u32, &[u8])]) -> Proposals {
    let mut p = Proposals::default();
    p.observe(at.clone(), &[key(1)], Reason::None);
    p.add_late(at.clone(), rungs.iter().map(|&(rank, text)| (rank, write(text))));
    p
}

/// WP-896. A kept name has its other spellings after the base, by rank and then by
/// text, and each text once. It starts on the base, and only `retry` leads on.
#[test]
fn wp896_late_rungs_follow_the_base() {
    let s = site(1, 2);
    let mut p = late(&s, &[(4, b"::a::f"), (3, b"b::f"), (3, b"a::f")]);
    // Another reader has one of them at another rank.
    p.add_late(s.clone(), [(5, write(b"a::f")), (2, write(b"::a::f"))]);
    let mut ls = p.reduce(terminal);
    let l = &ls.sites[&s];
    assert_eq!((l.chosen(), l.number(), l.rungs().len()), (&Rung::Base, 0, 1));
    let order = [write(b"::a::f"), write(b"a::f"), write(b"b::f")];
    assert_eq!(l.after_chosen().collect::<Vec<_>>(), order.iter().collect::<Vec<_>>());
    assert_eq!(l.late().iter().map(|(rank, _)| *rank).collect::<Vec<_>>(), [2, 3, 3]);
    // The ladder loop repairs at the base, as without them.
    assert!(!ls.advance(&s));
    assert_eq!(ls.sites[&s].chosen(), &Rung::Base);
    for (n, rung) in order.iter().enumerate() {
        assert!(ls.retry(&s, rung));
        let l = &ls.sites[&s];
        assert_eq!((l.chosen(), l.number()), (rung, n + 1));
        assert_eq!(l.after_chosen().count(), 2 - n);
        assert!(!ls.advance(&s));
    }
    ls.undo(&s);
    assert_eq!(ls.sites[&s].number(), 0);
}

/// WP-896. A place that a reader refuses, that a reader writes, or that is in a unit
/// has the ladder that it has without late rungs, in every order of the calls.
#[test]
fn wp896_a_refused_a_written_and_a_tied_place_have_no_late_rung() {
    type Rest = fn(&mut Proposals);
    let rest: [Rest; 5] = [
        |p| p.observe(site(1, 2), &[key(3)], Reason::SpellRejected),
        |p| p.add(offer(&site(1, 2), 1, b"x", 3)),
        |p| p.tie([&site(1, 2), &site(5, 6)]),
        // The body of a macro has the place.
        |p| {
            let body = Range { path: b"/t.h".to_vec(), lo: 0, hi: 9 };
            p.join_body(&site(0, 9), &body);
        },
        |p| p.reserve_definitions(&BTreeMap::from([(b"/t.h".to_vec(), BTreeMap::from([(0, 9)]))])),
    ];
    let at = site(1, 2);
    for (n, rest) in rest.into_iter().enumerate() {
        let run = |with: bool, first: bool| {
            let mut p = late(&at, &[]);
            if first {
                rest(&mut p);
            }
            if with {
                p.add_late(at.clone(), [(3, write(b"a::f"))]);
            }
            if !first {
                rest(&mut p);
            }
            p.reduce(terminal)
        };
        // The last two take from the table what is in it, and run after the offers.
        for first in if n < 3 { vec![true, false] } else { vec![false] } {
            let with = run(true, first);
            assert!(with.sites[&at].late().is_empty(), "{n}");
            assert_eq!(with, run(false, first), "{n}");
        }
    }
}

/// WP-896. A late rung is no proposal: a write that crosses the place keeps its own.
#[test]
fn wp896_a_late_rung_reserves_no_range() {
    let (kept, written) = (site(1, 5), site(3, 8));
    let mut p = late(&kept, &[(1, b"a::f")]);
    p.add(offer(&written, 9, b"x", 1));
    let ls = p.reduce(terminal);
    assert!(ls.dropped.is_empty());
    assert_eq!((ls.sites[&kept].number(), ls.sites[&written].number()), (0, 1));
    assert_eq!(ls.sites[&kept].late().len(), 1);
}

/// WP-987. A rung that the ladder does not have goes behind all others. It makes the
/// place a kept name only while it is chosen, and nothing leads to it.
#[test]
fn wp987_a_new_rung_goes_behind_the_others() {
    let s = site(1, 2);
    for own in [&[][..], &[(3, &b"a::f"[..])]] {
        let mut ls = late(&s, own).reduce(terminal);
        let before = ls.sites[&s].clone();
        let new = write(b"::b::f");
        assert!(ls.choose_late(&s, &new));
        let l = &ls.sites[&s];
        assert_eq!((l.chosen(), l.is_kept(), l.number()), (&new, true, own.len() + 1));
        assert_eq!((l.rungs(), l.late()), (before.rungs(), before.late()));
        assert_eq!(l.after_chosen().count(), own.len());
        assert!(!ls.advance(&s));
        // It is there now, and is not put in twice.
        ls.undo(&s);
        assert_eq!(ls.sites[&s].is_kept(), before.is_kept());
        assert_eq!(ls.sites[&s].after_chosen().count(), own.len());
        let one = ls.clone();
        assert!(ls.choose_late(&s, &new));
        ls.undo(&s);
        assert_eq!(ls, one);
        // One that the ladder has is taken where it stands.
        for (_, text) in own {
            assert!(ls.choose_late(&s, &write(text)));
            assert_eq!(ls.sites[&s].number(), 1);
        }
    }
}

/// WP-987. A place in a unit, one that is left out, and one that no table has take none.
#[test]
fn wp987_a_tied_or_dropped_place_takes_no_new_rung() {
    let (s, other) = (site(1, 2), site(5, 6));
    let mut p = late(&s, &[]);
    p.observe(other.clone(), &[key(1)], Reason::None);
    p.tie([&s, &other]);
    let mut ls = p.reduce(terminal);
    assert!(!ls.choose_late(&s, &write(b"::f")));
    assert!(!ls.choose_late(&site(8, 9), &write(b"::f")));
    let mut ls = late(&s, &[]).reduce(terminal);
    ls.dropped.insert(s.clone(), other);
    assert!(!ls.choose_late(&s, &write(b"::f")));
    assert_eq!(ls.sites[&s].chosen(), &Rung::Base);
}

/// WP-973: the name is the next form only after a path that ends in it.
#[test]
fn wp973_a_path_goes_to_its_last_component() {
    let s = site(1, 2);
    let goes_to_name = |forms: &[&[u8]]| {
        let mut p = Proposals::default();
        p.add(Proposal {
            rungs: (1..).zip(forms.iter().map(|text| write(text))).collect(),
            ..offer(&s, 1, b"", 1)
        });
        p.reduce(terminal).sites[&s].goes_to_name()
    };
    for (forms, goes) in [
        (&[&b"::a::f"[..], b"f"][..], true),
        (&[b"a::f", b"f"], true),
        (&[b"::f", b"f"], true),
        (&[b"::a::f"], false),
        (&[b"::a::f", b"g"], false),
        (&[b"::a::f", b"a::f", b"f"], false),
        (&[b"a::of", b"f"], false),
        (&[b"f", b"::a::f"], false),
        (&[b"::a::", b""], false),
    ] {
        assert_eq!(goes_to_name(forms), goes, "{forms:?}");
    }
}

/// WP-1050: a copy of a ladder shares its rungs and subjects.
#[test]
fn wp1050_a_copy_of_a_ladder_shares_its_rungs_and_subjects() {
    let ladder = Ladder {
        rungs: Arc::default(),
        proposed: 0,
        chosen_late: 0,
        subjects: Arc::default(),
        reasons: BTreeSet::new(),
        unit: None,
        current: 0,
    };
    let copy = ladder.clone();
    assert!(Arc::ptr_eq(&ladder.rungs, &copy.rungs), "the rungs were copied");
    assert!(Arc::ptr_eq(&ladder.subjects, &copy.subjects), "the subjects were copied");
}
