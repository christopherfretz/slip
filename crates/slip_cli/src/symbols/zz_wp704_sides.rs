//! Probe: the owners of a unit are those of its source and of its image.

use slip_exec::store::Access;

use super::*;
use crate::case_scratch;

#[test]
fn zz_wp863_owners_of_both_sides() {
    let dir = case_scratch::Scratch::in_temp("slip-zz-wp704-sides").unwrap();
    let store = Store::open(&dir, Access::Exclusive).unwrap();
    let golden = |bytes: &[u8]| Shard::from_json(&slip_model::json::parse(bytes).unwrap()).unwrap();
    let shard = |symbol: &str| {
        let mut shard =
            golden(include_bytes!("../../../slip_model/tests/golden/shard-verdict.json"));
        shard.observer = Digest([1; 32]);
        shard.verdict.as_mut().unwrap().pre = Digest([9; 32]);
        let mut owners = Owners::default();
        owners.symbols.insert((symbol.into(), Digest([3; 32])));
        shard.symbols = Some(publish(&store, b"/m.cpp", &[], &owners).unwrap());
        shard
    };
    let (source, image) = (shard("before"), shard("now"));
    let found = sides(&store, (&source, Digest([9; 32])), &image).unwrap().unwrap();
    assert_eq!(found.owners.of_symbol("before").count(), 1);
    assert_eq!(found.owners.of_symbol("now").count(), 1);
}
