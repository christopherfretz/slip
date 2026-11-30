#!/bin/bash
# baseline: run each target one at a time
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-172s2fu4 && source /Volumes/AgentWork/slip-helper/scripts/env.sh || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-review172s2fu4
L=/Volumes/AgentWork/slip-helper/.build/review-172/s2fu4/logs
for t in "$@"; do
  n=$(echo $t | tr ' ' '_' | tr -d '-')
  cargo test $t > $L/base_$n.log 2>&1
  echo "$t => $? $(grep -E '^test result' $L/base_$n.log | tail -1)"
done
