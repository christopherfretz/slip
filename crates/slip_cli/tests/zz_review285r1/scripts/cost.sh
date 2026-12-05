#!/bin/bash
# cost.sh: verify binary (non-ignored), main/head back to back, two pairs (second pair head first); bash `time` (includes children).
L=/Volumes/AgentWork/slip-helper/.build/review-285/r1/cost
mkdir -p $L
one() { # side i
  d=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-285r1; [ $1 = main ] && d=$d-main
  cd $d; unset CARGO_TARGET_DIR; source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
  { time SLIP_TEST_ROOT=/build/slip-helper/zz-review-285r1 cargo test -p slip_cli --test verify > $L/run-$1-$2.log 2>&1 ; } 2> $L/time-$1-$2.txt
  echo "$1 $2 $(tr '\n' ' ' < $L/time-$1-$2.txt) $(grep 'test result' $L/run-$1-$2.log)"
}
one main 0; one head 0   # warm builds
one main 1; one head 1
one head 2; one main 2
one main 3; one head 3
