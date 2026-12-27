#!/bin/bash
. $ENV_FILE; cd $BUILD/wt/758; export CARGO_TARGET_DIR=$BUILD/target/758
L=$BUILD/758-scratch/touched2.log; : > $L
r(){ echo "### $*" >> $L; bash $BUILD/heavy.sh "$@" >> $L 2>&1; echo "### rc $? $*" >> $L; }
r cargo xtask lint
r cargo test -p slip_cli --no-fail-fast --test verify_job --test declare --test census --test image --test migrate_survey --test transform_map --test cli -- --test-threads 4
r cargo test -p slip_cli --test migrate_run -- --test-threads 4 wp483 wp476 wp217 wp482 wp509 unlisted_declarations wp496_fold
r cargo test -p slip_cli --test verify -- --test-threads 4 wp483
grep -aE "^### rc|^test result|FAILED|failed$" $L
r cargo test -p slip_cli --no-fail-fast --test wp751_late_answer --test wp530_driver --test wp758_lost_reader
r cargo clippy -p slip_kiln -p slip_exec -p slip_reduce -p slip_verify -p slip_cli -p xtask --all-targets -- -D warnings
r cargo test -p slip_exec --test pool -- --test-threads 4
grep -aE "^### rc|^test result|FAILED|failed$" $L | tail -5
