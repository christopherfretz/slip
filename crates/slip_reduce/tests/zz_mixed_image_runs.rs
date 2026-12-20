//! Review probe: a mixed-image basis whose two images fall in different
//! first-pass runs (fan_in 2, three shards). Real plans have far more
//! observers than one run holds, so the merge of runs is the path a corpus takes.

mod common;

use common::*;
use slip_reduce::{ReduceError, reduce};

const A: &str = "/s/a.cc";

#[test]
fn zz_mixed_image_basis_across_runs_is_refused() {
    let mk = |i: usize, img: u8| {
        let mut s = ShardB::new(i).seed(d(1)).claim(replace(A, 0, 1, vec![lit("x")]).subjects(&[d(1)])).build();
        s.base_image = Some(d(img));
        s
    };
    let store = Store::new(vec![mk(0, 0x11), mk(1, 0x11), mk(2, 0x22)]);
    let mut o = options("zz_mixed_runs");
    o.fan_in = 2;
    let r = reduce(&script(), REQUEST, PLAN, 0, &store, &o);
    match r {
        Err(ReduceError::Input { message, .. }) => {
            assert!(message.contains("mixed-image basis"), "{message}");
        }
        other => panic!("a mixed-image basis across runs was not refused: {:?}", other.map(|x| x.edits.edits.len())),
    }
}
