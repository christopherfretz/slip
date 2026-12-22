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
    let mut batch = vec![requested(&[a], 1)];
    let mut trials = vec![];
    for growth in [b, c] {
        trials.push(batch[0].keys.clone());
        queue.tried.insert(batch[0].keys.clone());
        queue.split_or_grow(&table, &mut events, batch, Keys::from([growth]));
        let Some(next) = queue.take_ready(&Physical::default(), &failed, &mut vec![]) else {
            break;
        };
        batch = queue.pending.pop().unwrap();
        assert_eq!(batch[0].keys, next);
    }
    assert_eq!(trials, [Keys::from([a]), Keys::from([a, b])]);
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
