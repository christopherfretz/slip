#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208 && source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-208b
L=/Volumes/AgentWork/slip-helper/.build/review-208/b/fifty.log; : > $L
s=$(date +%s)
for i in $(seq 1 50); do
  r=$(cargo test -q -p slip_digest --lib records::tests::counterfactual_oracle_ 2>&1 | grep -E "test result")
  echo "$i $r" >> $L
done
echo "EXIT $(( $(date +%s)-s ))s" >> $L
s=$(date +%s); cargo test -q -p slip_cli --test pitfalls > /Volumes/AgentWork/slip-helper/.build/review-208/b/pitfalls.txt 2>&1; echo "PITFALLS rc=$? $(( $(date +%s)-s ))s" >> $L
