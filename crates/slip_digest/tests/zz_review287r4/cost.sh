#!/usr/bin/env bash
# Back-to-back CPU pairs (user+sys incl. children), taskset 0-3, 4 test threads, alternating order.
R=/Volumes/AgentWork/slip-helper/.build/review-287/r4
OUT=$R/cpu.txt
: > $OUT
TIMEFORMAT='%R %U %S'
one() { # side binary
  local wt=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-287r4; [ $1 = main ] && wt=$wt-main
  cd $wt && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
  local t
  t=$( { time taskset -c 0-3 env SLIP_TEST_ROOT=/build/slip-helper/zz-review-287r4 cargo test -q -p slip_digest --test $2 -- --test-threads=4 > $R/out/cost-$1-$2.log 2>&1; } 2>&1 )
  echo "$1 $2 wall/user/sys $t $(grep 'test result' $R/out/cost-$1-$2.log | tr '\n' ' ')" >> $OUT
}
for b in k7_partial_clang head_coverage; do
  one head $b; one main $b   # warm-up, discarded below
  for i in 1 2 3 4 5; do
    if [ $((i % 2)) = 0 ]; then one head $b; one main $b; else one main $b; one head $b; fi
  done
done
echo finished >> $OUT
