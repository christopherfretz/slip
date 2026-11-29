#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-178b
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null
export SLIP_TEST_ROOT=/build/slip-helper/rev178c-test
L=/Volumes/AgentWork/slip-helper/.build/review-178/c/mut
for m in "$@"; do
  out=$(python3 -I $L/apply.py $m) || { echo "$m APPLY-FAILED" >> $L/summary.txt; continue; }
  f=$(echo "$out" | awk '{print $3}')
  timeout 1200 cargo test -p xtask --test transform > $L/$m.log 2>&1
  rc=$?
  git checkout -- "$f"
  fails=$(grep -E '^    [a-z0-9_]+$' $L/$m.log | tr -d ' ' | tr '\n' ' ')
  echo "$m rc=$rc $(grep -E '^test result' $L/$m.log | head -1) FAILED: $fails" >> $L/summary.txt
done
echo ALL-DONE >> $L/summary.txt
