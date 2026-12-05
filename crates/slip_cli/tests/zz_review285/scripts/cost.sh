#!/bin/bash
# cost.sh: verify binary (non-ignored), main/head back to back, twice; bash `time` (includes children).
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
L=/Volumes/AgentWork/slip-helper/.build/review-285/cost
mkdir -p $L
for i in 1 2; do
  for side in main head; do
    d=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-285; [ $side = main ] && d=$d-main
    cd $d
    unset CARGO_TARGET_DIR; source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
    { time SLIP_TEST_ROOT=/build/slip-helper/zz-review-285 cargo test -p slip_cli --test verify > $L/run-$side-$i.log 2>&1 ; } 2> $L/time-$side-$i.txt
    echo "$side $i $(tr '\n' ' ' < $L/time-$side-$i.txt) $(grep 'test result' $L/run-$side-$i.log)"
  done
done
