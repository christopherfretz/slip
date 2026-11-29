#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-185c
L=/Volumes/AgentWork/slip-helper/.build/review-185/c/q6
mkdir -p $L
for t in "--lib" "--test tree_spine" "--test tree_spine_corpus" "--test map" "--test differ" "--test equal"; do
  n=$(echo $t | tr -d ' -')
  start=$(date +%s)
  cargo test -p slip_digest $t > $L/$n.log 2>&1
  rc=$?
  echo "$t rc=$rc $(( $(date +%s) - start ))s $(grep -E '^test result' $L/$n.log | tr '\n' ' ')" >> $L/summary.txt
done
echo DONE >> $L/summary.txt
