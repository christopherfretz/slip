#!/bin/bash
# WP-579 r2: compiles all test binaries of the three crates in one slot; edit while queued.
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/579 RUST_TEST_THREADS=6
cd $BUILD/wt/579
cargo test --no-run -p slip_refactor -p slip_reduce -p slip_cli > $BUILD/579-scratch/q2-build.log 2>&1
echo "exit $?" >> $BUILD/579-scratch/q2-build.log
