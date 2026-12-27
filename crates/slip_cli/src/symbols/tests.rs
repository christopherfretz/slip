use slip_exec::store::Access;
use slip_model::migrate::symbols::SymbolRole;

use super::*;
use crate::case_scratch;

fn key(n: u8) -> Digest {
    Digest([n; 32])
}

fn row(n: u8, symbol: &str) -> SymbolRow {
    SymbolRow { key: key(n), role: SymbolRole::Declaration, symbol: symbol.into() }
}

/// The names that a unit has published, of `(entity, name, always)`.
fn published(symbols: &[(u8, &str, bool)]) -> Vec<SymbolRow> {
    let dir = case_scratch::Scratch::in_temp("slip-wp713-symbols").unwrap();
    let store = Store::open(&dir, Access::Exclusive).unwrap();
    let symbols: Vec<Symbol> =
        symbols.iter().map(|(n, s, always)| Symbol { row: row(*n, s), always: *always }).collect();
    let id = publish(&store, b"/m.cpp", &symbols).unwrap();
    let blob = FactBlob::from_bytes(&store.read_blob(&id).unwrap().unwrap()).unwrap();
    SymbolRow::read(blob.row(FACT_KIND_SYMBOLS).unwrap()).unwrap()
}

#[test]
fn wp713_a_name_is_kept_if_a_rule_touches_it() {
    let symbols = [(1, "moves", true), (2, "stays", false), (3, "same", true), (4, "same", true)];
    assert_eq!(published(&symbols), [row(1, "moves"), row(3, "same"), row(4, "same")]);
}
