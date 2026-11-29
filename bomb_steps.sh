#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-185c
L=/Volumes/AgentWork/slip-helper/.build/review-185/c/run-bomb.log
: > $L
for cfg in "places 400000" "types 30000" "pruned_leafnodes 25000" "pruned_blocks 14000" "full_wide 28000" "full_binary 28000" "full_bomb_nested 1" "full_bomb_nested 4" "full_bomb_nested 1000" "pruned_leafnodes 600000" "full_wide 1999999" "full_binary 1999999" "places 2000000"; do
  set -- $cfg
  out=$(ZZ_BOMB=$1 ZZ_N=$2 timeout 900 cargo test -p slip_digest --test zz_review185c -- --exact zz_c_mem_bomb_step --nocapture 2>&1)
  rc=$?
  line=$(echo "$out" | grep -E "^BOMB|overflowed|killed|panicked" | head -3 | tr '\n' ' ')
  echo "$1 $2 rc $rc: $line" >> $L
done
echo DONE >> $L
