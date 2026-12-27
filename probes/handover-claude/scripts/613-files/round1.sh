#!/bin/bash
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/613 RUST_TEST_THREADS=6; cd $BUILD/wt/613
S=$BUILD/613-scratch
bash $BUILD/heavy.sh bash $S/b.sh > $S$BUILD.log 2>&1 || { echo "exit build" >> $S$BUILD.log; exit 1; }
echo "exit 0" >> $S$BUILD.log
cargo test -p slip_cli --test verify_wrong_images nominees -- --nocapture --test-threads 5 > $S/nom.log 2>&1; echo "exit $?" >> $S/nom.log
cargo test --no-fail-fast -p slip_model -p slip_verify > $S/mv.log 2>&1; echo "exit $?" >> $S/mv.log
cargo test --no-fail-fast -p slip_digest > $S/dig.log 2>&1; echo "exit $?" >> $S/dig.log
