//! Re-check 1 of WP-265 FR1 (probe, not for merge): the natural CPU of the
//! burn tests' case, to judge the margins of `BurnTicks` (question 4).

mod common;

use common::migrate_driver::{BurnTicks, migrate_fixtures_dir, run_case_burning};

#[test]
fn zz_review265r1_natural_ticks() {
    let case = migrate_fixtures_dir().join("move-block-renamed");
    for (name, burn) in [
        ("none", BurnTicks::default()),
        ("coord40", BurnTicks { coord: 40, ..BurnTicks::default() }),
        ("worker30", BurnTicks { worker: 30, ..BurnTicks::default() }),
        ("pre50", BurnTicks { pre_cb: 50, ..BurnTicks::default() }),
        ("cb25", BurnTicks { cb: 25, ..BurnTicks::default() }),
    ] {
        for rep in 0..3 {
            let res = run_case_burning(&case, burn).unwrap();
            eprintln!(
                "ZZ {name} rep{rep}: ticks={:?} parse_runs={}",
                res.thread_cpu_ticks, res.parse_runs
            );
        }
    }
}
