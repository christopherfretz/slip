#!/usr/bin/env bash
# Builds the test and kiln step binaries at head (rev-206c) and main (43cec8fc tree), JSON artifacts only.
Z=/build/slip-helper/zz-206c; L=$Z/logs
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=$Z/testroot
K="-p slip_kiln -p slip_digest -p slip_script -p slip_refactor -p slip_cli"
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206c
cargo test --no-run --message-format=json > $L/head_test.jsonl 2> $L/head_test.err; echo "head test $?" >> $L/eqbuild.done
cargo test --no-run --message-format=json $K > $L/head_kiln.jsonl 2> $L/head_kiln.err; echo "head kiln $?" >> $L/eqbuild.done
cargo metadata --no-deps --format-version 1 > $L/head_meta.json; echo "head meta $?" >> $L/eqbuild.done
cd $Z/main
export SLIP_TARGET_AUTO= CARGO_TARGET_DIR=$Z/target-main
cargo test --no-run --message-format=json > $L/main_test.jsonl 2> $L/main_test.err; echo "main test $?" >> $L/eqbuild.done
cargo test --no-run --message-format=json $K > $L/main_kiln.jsonl 2> $L/main_kiln.err; echo "main kiln $?" >> $L/eqbuild.done
echo EQBUILD_END >> $L/eqbuild.done
