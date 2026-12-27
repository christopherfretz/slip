#!/bin/bash
# t.sh <log> <cargo args...>: heavy-queued cargo test in the WP-613 worktree
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/613 RUST_TEST_THREADS=6; cd $BUILD/wt/613
L=$BUILD/613-scratch/$1.log; shift; bash $BUILD/heavy.sh cargo "$@" > $L 2>&1; echo "exit $?" >> $L
