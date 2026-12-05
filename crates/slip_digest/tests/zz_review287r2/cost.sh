#!/usr/bin/env bash
# Back-to-back CPU pairs; run under taskset -c 0-3.
R=/Volumes/AgentWork/slip-helper/.build/review-287/r2
OUT=$R/cpu.txt
: > $OUT
TIMEFORMAT='%R %U %S'
one() { # side binary
  local wt=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-287r2; [ $1 = main ] && wt=$wt-main
  cd $wt && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
  local t
  t=$( { time SLIP_TEST_ROOT=/build/slip-helper/zz-review-287r2 cargo test -q -p slip_digest --test $2 -- --test-threads=4 > $R/cost-$1-$2.log 2>&1; } 2>&1 )
  echo "$1 $2 wall/user/sys $t $(grep 'test result' $R/cost-$1-$2.log | tr '\n' ' ')" >> $OUT
}
for i in 1 2 3; do
  if [ $i = 2 ]; then one head head_coverage; one main head_coverage; else one main head_coverage; one head head_coverage; fi
done
for i in 1 2 3; do
  if [ $i = 2 ]; then one head k7_partial_clang; one main k7_partial_clang; else one main k7_partial_clang; one head k7_partial_clang; fi
done
echo finished >> $OUT
