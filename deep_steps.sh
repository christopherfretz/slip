#!/bin/bash
# Runs each deep-tree step in its own process (a stack overflow aborts the process).
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
L=/Volumes/AgentWork/slip-helper/.build/review-185/b/run-deep-steps.log
: > $L
for cfg in "10000 2048" "65000 8192" "65000 65536"; do
  set -- $cfg
  for step in decode spine_drop check locate holed copy; do
    out=$(ZZ_LEVELS=$1 ZZ_STACK_KB=$2 ZZ_STEP=$step SLIP_TEST_ROOT=/build/slip-helper/zz-185b timeout 600 cargo test -p slip_digest --test zz_review185b -- --exact zz_b_wa7_deep_step --nocapture 2>&1)
    rc=$?
    line=$(echo "$out" | grep -E "^STEP|overflowed" | head -2 | tr '\n' ' ')
    echo "levels $1 stack $2 KiB step $step rc $rc: $line" >> $L
  done
done
echo DONE >> $L
