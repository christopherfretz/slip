//! Review 256 r1 probes (not for merge). Each test states the behaviour the
//! review asks for and FAILS on the branch head 4933191e2.

use xtask::test_runner;

/// Residue (7), order dependence: cargo reports one package's two
/// build-script runs in an order that varies run to run on an unchanged tree
/// (observed with real cargo: the fresh replay of `cargo test --no-run` gives
/// `PFEAT=true` first in some runs and last in others, and the gate gave
/// `ci: ok` in 3 of 6 runs and `ci: FAILED (test)` in the other 3). The
/// parser's `out_dirs` therefore depends on message order, so the `test`
/// step's verdict does too. Asked: the same stream in either order gives the
/// same result (a refusal of the package, or the same `OUT_DIR`).
#[test]
fn zz_review_256r1_two_build_script_runs_are_order_dependent() {
    let run = |hash: &str, feat: &str| {
        format!(
            r#"{{"reason":"build-script-executed","package_id":"path+file:///w/p#0.1.0","linked_libs":[],"linked_paths":[],"cfgs":[],"env":[["PFEAT","{feat}"]],"out_dir":"/t/debug/build/p-{hash}/out"}}"#
        )
    };
    let test_art = r#"{"reason":"compiler-artifact","package_id":"path+file:///w/p#0.1.0","manifest_path":"/w/p/Cargo.toml","target":{"kind":["lib"],"name":"p","src_path":"/w/p/src/lib.rs"},"profile":{"test":true},"executable":"/t/debug/deps/p-dae6","fresh":false}"#;
    let (a, b) = (run("aaaa", "false"), run("bbbb", "true"));
    let one = test_runner::parse_cargo_messages(&format!("{a}\n{b}\n{test_art}\n"));
    let two = test_runner::parse_cargo_messages(&format!("{b}\n{a}\n{test_art}\n"));
    match (one, two) {
        (Err(_), Err(_)) => {}
        (Ok(x), Ok(y)) => assert_eq!(
            x.out_dirs.get("path+file:///w/p#0.1.0"),
            y.out_dirs.get("path+file:///w/p#0.1.0"),
            "the OUT_DIR given to p's tests depends on cargo's message order"
        ),
        (x, y) => panic!("order-dependent: {:?} / {:?}", x.is_ok(), y.is_ok()),
    }
}
