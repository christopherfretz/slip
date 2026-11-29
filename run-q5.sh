#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174g/testroot; mkdir -p $SLIP_TEST_ROOT
L=/Volumes/AgentWork/slip-helper/.build/review-174/g/logs/q5.log; : > $L
for a in "slip_apply --lib" "slip_apply --test insertions" "slip_model --lib" "slip_model --test insertions" "slip_reduce --test insertions" "slip_cli --test insertions"; do
  echo "=== $a" >> $L
  timeout 1500 cargo test -p $a >> $L 2>&1; echo "EXIT $a = $?" >> $L
done
echo Q5DONE >> $L
