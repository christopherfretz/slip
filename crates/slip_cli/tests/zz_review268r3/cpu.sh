#!/bin/bash
# back-to-back verify CPU: head vs main test sources (no production code differs)
set -u
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-268r3
L=/Volumes/AgentWork/slip-helper/.build/review-268/r3/logs
cd $W && source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-268r3
B=/build/slip-helper/zz-review-268r3/cpu-src; mkdir -p $B
cp crates/slip_cli/tests/verify.rs $B/head-verify.rs; cp crates/slip_cli/tests/verify/wp268_attributes.rs $B/head-attr.rs
git show origin/main:crates/slip_cli/tests/verify.rs > $B/main-verify.rs
use() { if [ $1 = main ]; then cp $B/main-verify.rs crates/slip_cli/tests/verify.rs; rm -f crates/slip_cli/tests/verify/wp268_attributes.rs;
        else cp $B/head-verify.rs crates/slip_cli/tests/verify.rs; cp $B/head-attr.rs crates/slip_cli/tests/verify/wp268_attributes.rs; fi; }
run() { use $1; cargo test -p slip_cli --test verify --no-run > $L/cpu-build-$1-$2.log 2>&1 || { echo build-fail $1; return; }
  TIMEFORMAT="$1 run$2 wall=%R user=%U sys=%S"; { time cargo test -p slip_cli --test verify > $L/cpu-run-$1-$2.log 2>&1 ; } 2>> $L/cpu.txt
  grep '^test result' $L/cpu-run-$1-$2.log | sed "s/^/$1 run$2 /" >> $L/cpu.txt; }
: > $L/cpu.txt
run head 1; run main 1; run head 2; run main 2
use head; git status --short crates/slip_cli/tests/verify.rs crates/slip_cli/tests/verify >> $L/cpu.txt; echo done >> $L/cpu.txt
