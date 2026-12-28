//! Probe: a refusal that names nothing that moves ends the narrow steps.

use super::*;

#[test]
fn zz_wp863_no_narrow_step_after_a_refusal_that_names_nothing() {
    let refusal = |movers: &[u8], symbol: &str| {
        let mut refusal = Refusal::default();
        refusal.movers = movers.iter().map(|n| Digest([*n; 32])).collect();
        refusal.nameless = BTreeSet::from([symbol.to_owned()]);
        refusal
    };
    let mut narrow = Narrow::default();
    assert!(!narrow.takes(&refusal(&[], "a")));
    assert!(!narrow.takes(&refusal(&[1], "b")));
}
