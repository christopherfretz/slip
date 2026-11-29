#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-185c
L=/Volumes/AgentWork/slip-helper/.build/review-185/c/run-nest.log
: > $L
for c in try lambda stmtexpr requires localclass elseif condvar initlist paren ternary blockfn staticassert rangefor; do
  for d in ${ZZ_DEPTHS:-600 3000}; do
    out=$(ZZ_CONSTRUCT=$c ZZ_DEPTH=$d timeout 900 cargo test -p slip_digest --test zz_review185c -- --exact zz_c_nesting_step --nocapture 2>&1)
    rc=$?
    line=$(echo "$out" | grep -E "^NEST|overflowed|capped-run|panicked" | head -3 | tr '\n' ' ')
    echo "$c $d rc $rc: $line" >> $L
  done
done
echo DONE >> $L
