//! Fact kind 41, the front end's symbols (`slip_model::migrate::symbols`, WP-713).

use slip_model::Digest;
use slip_model::migrate::symbols::{FACT_KIND_SYMBOLS, SymbolRole, SymbolRow};
use slip_model::migrate::{FactBlob, FactRow};

fn row(key: u8, role: SymbolRole, symbol: &[u8]) -> SymbolRow {
    SymbolRow { key: Digest([key; 32]), role, symbol: symbol.to_vec() }
}

fn blob(payload: Vec<u8>) -> FactBlob {
    FactBlob::new(b"/w/a.cpp".to_vec(), vec![FactRow { kind: FACT_KIND_SYMBOLS, payload }])
}

#[test]
fn rows_round_trip_in_a_fact_blob() {
    let mut rows: Vec<_> = SymbolRole::ALL.iter().map(|r| row(1, *r, b"_ZN1SC1Ev")).collect();
    // One entity with two symbols of one role, and one symbol of two entities.
    rows.push(row(2, SymbolRole::Declaration, b"_Z1fv"));
    rows.push(row(2, SymbolRole::Declaration, b"_Z1gv"));
    rows.push(row(3, SymbolRole::Declaration, b"_Z1gv"));
    rows.push(row(4, SymbolRole::Declaration, b"not \xff utf-8"));
    for rows in [Vec::new(), rows] {
        let fact = SymbolRow::row(&rows);
        assert_eq!(fact.kind, 41);
        let bytes = FactBlob::new(b"/w/a.cpp".to_vec(), vec![fact]).to_bytes();
        let back = FactBlob::from_bytes(&bytes).unwrap();
        assert_eq!(SymbolRow::read(back.row(FACT_KIND_SYMBOLS).unwrap()).unwrap(), rows);
    }
}

#[test]
fn a_role_is_one_of_five() {
    let bytes = |role: u8| {
        let mut b = vec![1];
        b.extend([7; 32]);
        b.extend([role, 1, b'f']);
        b
    };
    for (i, role) in SymbolRole::ALL.into_iter().enumerate() {
        let at = u8::try_from(i).unwrap();
        assert_eq!(SymbolRow::read(&bytes(at)).unwrap(), [row(7, role, b"f")], "{}", role.name());
    }
    assert!(SymbolRow::read(&bytes(5)).is_err());
}

#[test]
fn what_is_not_canonical_is_refused() {
    let one = |r: &SymbolRow| SymbolRow::row(std::slice::from_ref(r)).payload[1..].to_vec();
    let (f, g) = (row(1, SymbolRole::Declaration, b"f"), row(1, SymbolRole::Declaration, b"g"));
    let two = |a, b| [vec![2], one(a), one(b)].concat();
    blob(two(&f, &g)).validate().unwrap();
    let nameless = row(1, SymbolRole::Declaration, b"");
    let mut long = two(&f, &g);
    long.push(0);
    let short = two(&f, &g)[..40].to_vec();
    for bad in [two(&g, &f), two(&f, &f), [vec![1], one(&nameless)].concat(), long, short] {
        assert!(blob(bad.clone()).validate().is_err(), "{bad:?}");
    }
}
