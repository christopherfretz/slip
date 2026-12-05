#!/bin/bash
# back-to-back verify CPU (user+sys incl. children), head vs origin/main test sources; restores head after.
set -u
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-268r4
L=$W/crates/slip_cli/tests/zz_review268r4/logs/cpu; mkdir -p $L
cd $W && source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-268r4
use() { if [ $1 = main ]; then git show origin/main:crates/slip_cli/tests/verify.rs > crates/slip_cli/tests/verify.rs
          rm -f crates/slip_cli/tests/verify/wp268_attributes.rs crates/slip_cli/tests/verify/wp268_neighbours.rs
        else git checkout -q HEAD -- crates/slip_cli/tests/verify.rs crates/slip_cli/tests/verify/wp268_attributes.rs crates/slip_cli/tests/verify/wp268_neighbours.rs; fi; }
run() { use $1; cargo test -p slip_cli --test verify --no-run > $L/build-$1-$2.log 2>&1 || { echo build-fail $1 >> $L/cpu.txt; return; }
  TIMEFORMAT="$1 run$2 wall=%R user=%U sys=%S"; { time cargo test -p slip_cli --test verify > $L/run-$1-$2.log 2>&1 ; } 2>> $L/cpu.txt
  grep '^test result' $L/run-$1-$2.log | sed "s/^/$1 run$2 /" >> $L/cpu.txt; }
: > $L/cpu.txt
run head 1; run main 1; run head 2; run main 2; run head 3; run main 3
use head; git status --short crates/slip_cli/tests/verify.rs crates/slip_cli/tests/verify >> $L/cpu.txt
echo done >> $L/cpu.txt
