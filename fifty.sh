#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208 && source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-208
L=/Volumes/AgentWork/slip-helper/.build/review-208/fifty.log; : > $L
s=$(date +%s)
for i in $(seq 1 50); do
  r=$(cargo test -q -p slip_digest --lib records::tests::counterfactual_oracle_ 2>&1 | grep -E "test result")
  echo "$i $r" >> $L
done
echo "EXIT $(( $(date +%s)-s ))s" >> $L
