#!/bin/bash
# Each chain step in its own process (a stack overflow aborts the process).
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
L=/Volumes/AgentWork/slip-helper/.build/review-185/b/run-chain-steps.log
: > $L
for cfg in "$@"; do
  n=${cfg%:*}; step=${cfg#*:}
  out=$(ZZ_N=$n ZZ_STEP=$step SLIP_TEST_ROOT=/build/slip-helper/zz-185b timeout 1200 cargo test -p slip_digest --test zz_review185b -- --exact zz_b_chain_step --nocapture 2>&1)
  rc=$?
  echo "== n $n step $step rc $rc" >> $L
  echo "$out" | grep -E "^STEP|overflowed|error:" >> $L
done
echo DONE >> $L
