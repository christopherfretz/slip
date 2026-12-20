//! Review probe for WP-468 (round 2): the fact-38 reader refuses a token
//! outside its recorded replacement list. Not for landing as-is.
use slip_model::migrate::body::{BodyUse, Delivery};
use std::collections::BTreeSet;

fn row(replacement: (u64, u64)) -> BodyUse {
    BodyUse {
        lo: 20,
        hi: 26,
        replacement,
        name: "DECL".into(),
        invocation: b"/src/a.cpp".to_vec(),
        offset: 8,
        line: 2,
        column: 1,
        names: BTreeSet::new(),
        delivery: Delivery::Opening(BTreeSet::new()),
    }
}

#[test]
fn zz_wp468_token_outside_replacement_list_is_malformed() {
    let ok = BodyUse::row(&BTreeSet::from([row((10, 40))]));
    assert_eq!(BodyUse::read(&ok.payload).unwrap(), vec![row((10, 40))]);
    for bad in [(21, 40), (10, 25)] {
        let payload = BodyUse::row(&BTreeSet::from([row(bad)])).payload;
        let err = BodyUse::read(&payload).expect_err("token outside replacement list");
        assert!(format!("{err:?}").contains("token outside replacement list"), "{err:?}");
    }
}
