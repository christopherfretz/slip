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
fn published(symbols: &[(u8, &str, bool)], more: &[u8]) -> Vec<SymbolRow> {
    let dir = case_scratch::Scratch::in_temp("slip-wp713-symbols").unwrap();
    let store = Store::open(&dir, Access::Exclusive).unwrap();
    let symbols: Vec<Symbol> =
        symbols.iter().map(|(n, s, always)| Symbol { row: row(*n, s), always: *always }).collect();
    let more = more.iter().map(|n| key(*n)).collect();
    let id = publish(&store, b"/m.cpp", &symbols, &more).unwrap();
    let blob = FactBlob::from_bytes(&store.read_blob(&id).unwrap().unwrap()).unwrap();
    SymbolRow::read(blob.row(FACT_KIND_SYMBOLS).unwrap()).unwrap()
}

#[test]
fn wp713_a_name_is_kept_if_a_rule_touches_it_or_a_text_changed_in_it() {
    let symbols = [(1, "moves", true), (2, "stays", false), (3, "other", false)];
    assert_eq!(published(&symbols, &[]), [row(1, "moves")]);
    assert_eq!(published(&symbols, &[2]), [row(1, "moves"), row(2, "stays")]);
}

/// A name of two entities stays one of two, also when a text changed in only
/// one of them.
#[test]
fn wp713_a_name_of_two_entities_is_kept_for_both() {
    let symbols = [(1, "same", false), (2, "same", false), (3, "other", false)];
    let image = published(&symbols, &[2]);
    assert_eq!(image, [row(1, "same"), row(2, "same")]);
    let mut source = Vec::new();
    complete(&mut source, &image, &BTreeSet::from([key(2)]));
    assert_eq!(source, image);
}

/// The source has its own name of what a rule touches. What the image alone
/// has is not taken for a name of the source.
#[test]
fn wp713_the_source_gets_no_name_of_what_a_rule_touches() {
    let mut source = vec![row(1, "before")];
    let image = [row(1, "after"), row(2, "stays"), row(3, "new")];
    complete(&mut source, &image, &BTreeSet::from([key(1), key(2)]));
    assert_eq!(source, [row(1, "before"), row(2, "stays")]);
}
