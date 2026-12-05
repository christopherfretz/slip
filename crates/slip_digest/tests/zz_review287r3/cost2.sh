#!/usr/bin/env bash
# Back-to-back CPU pairs (user+sys incl. children), taskset 0-3, 4 test threads.
R=/Volumes/AgentWork/slip-helper/.build/review-287/r3
OUT=$R/cpu2.txt
: > $OUT
TIMEFORMAT='%R %U %S'
one() { # side binary
  local wt=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-287r3; [ $1 = main ] && wt=$wt-main
  cd $wt && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
  local t
  t=$( { time taskset -c 0-3 env SLIP_TEST_ROOT=/build/slip-helper/zz-review-287r3 cargo test -q -p slip_digest --test $2 -- --test-threads=4 --exact k7_partial_wrong_images_rebind_in_clang19 > $R/out/cost-$1-$2.log 2>&1; } 2>&1 )
  echo "$1 $2 wall/user/sys $t $(grep 'test result' $R/out/cost-$1-$2.log | tr '\n' ' ')" >> $OUT
}
for b in k7_partial_clang; do
  for i in 1 2 3 4; do
    if [ $((i % 2)) = 0 ]; then one head $b; one main $b; else one main $b; one head $b; fi
  done
done
echo finished >> $OUT
