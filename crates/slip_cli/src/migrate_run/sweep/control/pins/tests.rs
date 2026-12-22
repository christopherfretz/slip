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
