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

/// The rows of a source and an image are joined only if verify compared these
/// two shards, of one command. With no rows on a side nothing is known.
#[test]
fn wp713_rows_join_only_for_the_shards_that_verify_compared() {
    let dir = case_scratch::Scratch::in_temp("slip-wp713-sides").unwrap();
    let store = Store::open(&dir, Access::Exclusive).unwrap();
    let golden = |bytes: &[u8]| Shard::from_json(&slip_model::json::parse(bytes).unwrap()).unwrap();
    let shard = |symbol: &str| {
        let mut shard =
            golden(include_bytes!("../../../slip_model/tests/golden/shard-verdict.json"));
        shard.observer = key(1);
        shard.verdict.as_mut().unwrap().pre = key(9);
        let rows = [Symbol { row: row(3, symbol), always: true }];
        shard.symbols = Some(publish(&store, b"/m.cpp", &rows).unwrap());
        shard
    };
    let (source, image) = (shard("before"), shard("now"));
    let found = sides(&store, (&source, key(9)), &image).unwrap().unwrap();
    assert_eq!(found.both(), (&[row(3, "before")][..], &[row(3, "now")][..]));
    let none = |source: &Shard, id, image: &Shard| {
        assert!(sides(&store, (source, id), image).unwrap().is_none());
    };
    none(&source, key(8), &image);
    none(&Shard { observer: key(2), ..source.clone() }, key(9), &image);
    none(&source, key(9), &Shard { verdict: None, ..image.clone() });
    none(&Shard { symbols: None, ..source.clone() }, key(9), &image);
    none(&source, key(9), &Shard { symbols: None, ..image });
}
