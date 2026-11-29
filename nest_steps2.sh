#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-185c
L=/Volumes/AgentWork/slip-helper/.build/review-185/c/run-nest2.log
: > $L
for c in ${ZZ_CONS:-staticassert tryhandler lambdaparam requiresC rangedesig rangeforinit}; do
  for d in ${ZZ_DEPTHS:-600 3000}; do
    out=$(ZZ_CONSTRUCT=$c ZZ_DEPTH=$d timeout 600 cargo test -p slip_digest --test zz_review185c -- --exact zz_c_nesting_step --nocapture 2>&1)
    rc=$?
    line=$(echo "$out" | grep -E "^NEST|overflowed|capped-run|panicked|error" | head -3 | tr '\n' ' ')
    echo "$c $d rc $rc: $line" >> $L
  done
done
echo DONE >> $L
