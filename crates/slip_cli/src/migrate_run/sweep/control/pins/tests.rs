use super::*;
use slip_model::migrate::{HoldClass, HoldRoute, HoldRow, RouteKind, UnitRef};

fn lookup(bringers: &[Digest], found: Digest) -> HoldRow {
    HoldRow {
        site: 1,
        class: HoldClass::HOp,
        holder: None,
        routes: vec![HoldRoute {
            found: UnitRef::Keyed(found),
            kind: RouteKind::AdlNs {
                bringers: bringers.iter().copied().map(UnitRef::Keyed).collect(),
            },
        }],
    }
}

#[test]
fn wp552_only_newly_broken_routes_propagate_across_atomic_writes() {
    let [ty, op, alias, other, unrelated, stay] = std::array::from_fn(|i| Digest([i as u8; 32]));
    let mut table = Physical::default();
    let movers = Keys::from([ty, op, alias, other, unrelated]);
    let rows = vec![lookup(&[ty], op), lookup(&[alias], other), lookup(&[stay], unrelated)];
    table.lookups.insert(b"/a.h".to_vec(), BTreeMap::from([(1, rows)]));
    let group = Keys::from([op, alias]);
    let closed = table.pin_family(&Keys::from([ty]), &movers, &[group]);
    assert_eq!(closed, Keys::from([ty, op, alias, other]));
    assert!(!closed.contains(&unrelated));
    let broken = |keys: &Keys| {
        table.broken(b"/a.h", 0, 2, &|k| !movers.contains(k) || keys.contains(k)).count()
    };
    assert_eq!(broken(&Keys::new()), 1);
    assert_eq!(broken(&Keys::from([ty])), 2);
    assert_eq!(broken(&closed), 1);
}

#[test]
fn wp552_twenty_requests_share_the_same_physical_family() {
    let a = Digest([1; 32]);
    let b = Digest([2; 32]);
    let mut table = Physical::default();
    table.tie(a, b);
    let queue = Queue { original: Keys::from([a, b]), ..Queue::default() };
    let mut requests = BTreeMap::<Keys, Family>::new();
    for i in 0..20 {
        requests
            .entry(Keys::from([if i % 2 == 0 { a } else { b }]))
            .or_default()
            .requesters
            .insert([i; 32]);
    }
    let units = queue.candidates(&table, requests);
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].keys, queue.original);
    assert_eq!(units[0].requesters.len(), 20);
}

#[test]
fn wp552_alternative_live_bringer_needs_no_operator_pin() {
    let [a, b, op] = std::array::from_fn(|i| Digest([i as u8; 32]));
    let mut table = Physical::default();
    table.lookups.insert(b"/a.h".to_vec(), BTreeMap::from([(1, vec![lookup(&[a, b], op)])]));
    let movers = Keys::from([a, b, op]);
    let seed = Keys::from([a]);
    assert_eq!(table.pin_family(&seed, &movers, &[]), seed);
    assert_eq!(table.pin_family(&Keys::from([a, b]), &movers, &[]), movers);
}

fn requested(keys: &[Digest], reader: u8) -> Family {
    Family {
        keys: keys.iter().copied().collect(),
        requesters: Readers::from([[reader; 32]]),
        ..Family::default()
    }
}

#[test]
fn wp552_a_second_regression_declines_the_grown_family() {
    let [a, b, c] = std::array::from_fn(|i| Digest([i as u8; 32]));
    let mut queue = Queue { original: Keys::from([a, b, c]), cap: 3, ..Queue::default() };
    let table = Physical::default();
    let mut events = vec![];
    let failed = Readers::from([[1; 32]]);
    queue.tried.insert(Keys::from([a]));
    queue.split_or_grow(&table, &mut events, vec![requested(&[a], 1)], Keys::from([b]));
    let grown = queue.take_ready(&table, &failed, &mut events).unwrap();
    assert_eq!(grown, Keys::from([a, b]));
    queue.tried.insert(grown);
    let batch = queue.pending.pop().unwrap();
    queue.split_or_grow(&table, &mut events, batch, Keys::from([c]));
    assert_eq!(queue.take_ready(&table, &failed, &mut events), None);
    assert!(queue.pending.is_empty());
    assert!(events.is_empty());
    assert!(!queue.tried.contains(&Keys::from([a, b, c])));
}

#[test]
fn wp552_a_refuted_set_cannot_return_through_another_request() {
    let [a, b, c] = std::array::from_fn(|i| Digest([i as u8; 32]));
    let mut queue = Queue {
        original: Keys::from([a, b, c]),
        cap: 3,
        tried: BTreeSet::from([Keys::from([a, b])]),
        pending: vec![vec![requested(&[c], 2)]],
        ..Queue::default()
    };
    queue.split_or_grow(
        &Physical::default(),
        &mut vec![],
        vec![requested(&[b], 1)],
        Keys::from([a]),
    );
    assert_eq!(
        queue.take_ready(&Physical::default(), &Readers::from([[1; 32], [2; 32]]), &mut vec![]),
        Some(Keys::from([c]))
    );
}

#[test]
fn wp552_bisection_never_tries_the_harmful_member_alone() {
    let [a, b, c, d] = std::array::from_fn(|i| Digest([i as u8; 32]));
    let mut queue = Queue { original: Keys::from([a, b, c, d]), cap: 2, ..Queue::default() };
    let batch = vec![requested(&[a, b], 1), requested(&[c, d], 2)];
    let failed = Readers::from([[1; 32], [2; 32]]);
    queue.split_or_grow(&Physical::default(), &mut vec![], batch, Keys::from([c]));
    assert_eq!(
        queue.take_ready(&Physical::default(), &failed, &mut vec![]),
        Some(Keys::from([a, b]))
    );
    queue.pending.pop();
    queue.kept.extend([a, b]);
    assert_eq!(
        queue.take_ready(&Physical::default(), &failed, &mut vec![]),
        Some(Keys::from([a, b, c, d]))
    );
}

#[test]
fn wp552_two_separate_pins_together_disable_the_last_bringer() {
    let [a, b, op] = std::array::from_fn(|i| Digest([i as u8; 32]));
    let mut table = Physical::default();
    table.lookups.insert(b"/a.h".to_vec(), BTreeMap::from([(1, vec![lookup(&[a, b], op)])]));
    let original = Keys::from([a, b, op]);
    let batch = vec![requested(&[a], 1), requested(&[b], 2)];
    let rejected = Readers::from([[1; 32], [2; 32]]);
    let mut events = vec![];
    for cap in [1, 2, 3] {
        let mut queue = Queue {
            original: original.clone(),
            cap,
            pending: vec![batch.clone()],
            ..Queue::default()
        };
        let next = queue.take_ready(&table, &rejected, &mut events);
        if cap == 3 {
            assert_eq!(next, Some(original.clone()));
            assert_eq!(queue.pending[0][0].keys, Keys::from([a]));
            assert_eq!(queue.pending[0][1].keys, Keys::from([b]));
        } else {
            assert_eq!(next, Some(Keys::from([a])));
            queue.pending.pop();
            queue.kept.insert(a);
            assert_eq!(
                queue.take_ready(&table, &rejected, &mut events),
                (cap == 2).then(|| original.clone())
            );
        }
    }
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].get("decision"), Some(&Value::Str("closure_over_cap".into())));
    assert_eq!(events[0].get("size"), Some(&json_u64(2)));
}

#[test]
fn wp552_replay_requires_the_same_directive_owner_and_nominating_reader() {
    use slip_reduce::fold::Nominee;
    use slip_reduce::ladder::{Piece, Proposal};

    let [key, reader, other] = std::array::from_fn(|i| Digest([i as u8; 32]));
    let at = site(b"/m.cpp", 55, 58);
    let Site::Range(r) = &at else { unreachable!() };
    let write = Rung::replace(vec![Piece::Literal(b"::acme::sub".to_vec())]);
    let change = Change::Step(at.clone(), write.clone(), Rung::Base);
    let fresh = |owner, text: Option<Rung>| {
        let mut offers = Proposals::default();
        offers.observe(at.clone(), &[owner], Reason::None);
        if let Some(rung) = text {
            offers.add(Proposal {
                site: at.clone(),
                subjects: vec![owner],
                rungs: vec![(1, rung)],
                unit: vec![],
            });
        }
        Projection {
            ladders: offers.reduce(|_, _| Base { rank: 0, start: true }),
            ..Projection::default()
        }
    };
    let mut accepted = fresh(key, Some(write.clone()));
    assert!(accepted.ladders.advance(&at));
    accepted.ladders.nominations.insert(r.clone(), reader);
    let frame = Frame::capture(&accepted);
    let mut table = Physical::default();
    let extent = (39, 59);
    let owner = (55, 58, key, true);
    table.directives.entry(r.path.clone()).or_default().entry(extent).or_default().insert(owner);
    table
        .nominees
        .entry(r.path.clone())
        .or_default()
        .entry(extent)
        .or_default()
        .entry(reader)
        .or_default()
        .insert(Nominee::default());

    // An ordinary lookup at this position need not have the directive's key.
    let mut p = fresh(other, None);
    p.restore_nomination(&frame, &table, &change);
    assert_eq!(p.ladders.nominations.get(r), Some(&reader));
    assert_eq!(p.ladders.sites[&at].chosen(), &Rung::Base);
    assert!(p.ladders.retry(&at, &write));
    assert_eq!(p.ladders.sites[&at], accepted.ladders.sites[&at]);

    for case in [
        "owner",
        "missing_reader",
        "other_reader",
        "ambiguous",
        "offered",
        "joined",
        "dropped",
        "claimed",
    ] {
        let mut p = fresh(other, None);
        let mut table = table.clone();
        let owners = table.directives.get_mut(&r.path).unwrap().get_mut(&extent).unwrap();
        match case {
            "owner" => *owners = BTreeSet::from([(55, 58, other, true)]),
            "missing_reader" => table.nominees.clear(),
            "other_reader" => {
                let readers = table.nominees.get_mut(&r.path).unwrap().get_mut(&extent).unwrap();
                let rows = readers.remove(&reader).unwrap();
                readers.insert(other, rows);
            }
            "ambiguous" => {
                owners.insert((55, 58, other, true));
            }
            "claimed" => {
                p.ladders.nominations.insert(r.clone(), other);
            }
            "offered" => {
                p = fresh(other, Some(Rung::replace(vec![Piece::Literal(b"::other".to_vec())])));
            }
            "joined" => p.ladders.sites.get_mut(&at).unwrap().unit = Some(key),
            "dropped" => {
                p.ladders.dropped.insert(at.clone(), site(b"/m.cpp", 54, 59));
            }
            _ => unreachable!(),
        }
        let before = p.ladders.sites.clone();
        let nominations = p.ladders.nominations.clone();
        p.restore_nomination(&frame, &table, &change);
        assert_eq!(p.ladders.nominations, nominations, "{case}");
        assert_eq!(p.ladders.sites, before, "{case}");
        assert!(!p.ladders.retry(&at, &write), "{case}");
    }
}
