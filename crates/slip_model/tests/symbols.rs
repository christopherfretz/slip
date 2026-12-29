//! Fact kind 41, the front end's symbols (`slip_model::migrate::symbols`, WP-713).

use slip_model::Digest;
use slip_model::migrate::symbols::{
    FACT_KIND_NAME_TEXTS, FACT_KIND_OWNERS, FACT_KIND_SYMBOLS, NameTexts, Owners, SymbolRole,
    SymbolRow,
};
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
fn a_role_is_one_of_nine() {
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
    assert!(SymbolRow::read(&bytes(9)).is_err());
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

/// `spec/landed/migrate/WP-863.md` §1: the owners stand beside the rows, and
/// each entity and symbol gives all its units.
#[test]
fn owners_round_trip_in_a_fact_blob() {
    let id = |n| Digest([n; 32]);
    let owners = Owners {
        members: [(id(1), id(7)), (id(1), id(8)), (id(2), id(7))].into(),
        symbols: [(b"_Zf".to_vec(), id(7)), (b"_Zf1".to_vec(), id(8)), (b"\xff".to_vec(), id(9))]
            .into(),
    };
    for owners in [Owners::default(), owners.clone()] {
        let fact = owners.row();
        assert_eq!(fact.kind, 42);
        let rows = vec![SymbolRow::row(&[]), fact];
        let bytes = FactBlob::new(b"/w/a.cpp".to_vec(), rows).to_bytes();
        let back = FactBlob::from_bytes(&bytes).unwrap();
        assert_eq!(Owners::read(back.row(FACT_KIND_OWNERS).unwrap()).unwrap(), owners);
    }
    let member = |n| owners.of_member(id(n)).collect::<Vec<_>>();
    assert_eq!([member(1), member(2), member(3)], [vec![id(7), id(8)], vec![id(7)], vec![]]);
    let symbol = |s| owners.of_symbol(s).collect::<Vec<_>>();
    assert_eq!([symbol("_Zf"), symbol("_Zf1"), symbol("_Z")], [vec![id(7)], vec![id(8)], vec![]]);
}

#[test]
fn owners_that_are_not_canonical_are_refused() {
    let list = |rows: &[Vec<u8>]| [vec![u8::try_from(rows.len()).unwrap()], rows.concat()].concat();
    let member = |key: u8, unit: u8| [[key; 32], [unit; 32]].concat();
    let symbol =
        |name: &[u8], unit: u8| [&[u8::try_from(name.len()).unwrap()], name, &[unit; 32]].concat();
    let read = |members: &[Vec<u8>], symbols: &[Vec<u8>]| {
        Owners::read(&[list(members), list(symbols)].concat())
    };
    let (f, g) = (symbol(b"f", 1), symbol(b"g", 1));
    assert!(read(&[member(1, 1), member(1, 2)], &[f.clone(), g.clone()]).is_ok());
    assert!(read(&[member(1, 2), member(1, 1)], &[]).is_err());
    assert!(read(&[member(1, 1), member(1, 1)], &[]).is_err());
    assert!(read(&[], &[g, f.clone()]).is_err());
    assert!(read(&[], &[f.clone(), f]).is_err());
    assert!(read(&[], &[symbol(b"", 1)]).is_err());
    assert!(Owners::read(&[0, 0, 0]).is_err());
}

#[test]
fn wp933_the_uses_of_the_names_of_functions_round_trip() {
    let written = NameTexts::Pointer([b"".to_vec(), b"a \xff".to_vec()].into());
    for texts in [NameTexts::Unused, NameTexts::Macro, NameTexts::Value, written] {
        let bytes = FactBlob::new(b"/w/a.cpp".to_vec(), vec![texts.row()]).to_bytes();
        let back = FactBlob::from_bytes(&bytes).unwrap();
        assert_eq!(NameTexts::read(back.row(FACT_KIND_NAME_TEXTS).unwrap()).unwrap(), texts);
    }
    for bad in [&[][..], &[4], &[0, 0], &[3, 2, 1, b'b', 1, b'a'], &[3, 2, 1, b'a', 1, b'a']] {
        assert!(NameTexts::read(bad).is_err(), "{bad:?}");
    }
}
