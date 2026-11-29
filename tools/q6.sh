#!/bin/bash
# usage: q6.sh LABEL  -- runs the Q6 targets in the rev-106b worktree, one cargo at a time, with wall times
L=$1; LOG=/Volumes/AgentWork/slip-helper/.build/review-106/c/logs/q6_$L
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b && source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-106c
echo "head $(git rev-parse --short HEAD) kiln $(git -C kiln rev-parse --short HEAD)" > $LOG.summary
timeout 1800 cargo test -p slip_digest -p slip_cli --no-run > $LOG.build.log 2>&1; echo "build rc=$?" >> $LOG.summary
for t in "slip_digest --lib" "slip_digest --test indeterminate" "slip_digest --test tables" "slip_digest --test differ" "slip_digest --test equal" "slip_cli --test pitfalls"; do
  n=$(echo $t | tr ' ' '_' | tr -d '-'); s=$(date +%s.%N)
  timeout 1800 cargo test -p $t > $LOG.$n.log 2>&1; rc=$?; e=$(date +%s.%N)
  echo "$t rc=$rc wall=$(python3 -c "print(round($e - $s, 1))")s $(grep -h '^test result' $LOG.$n.log | tr '\n' ' ')" >> $LOG.summary
done
echo Q6DONE >> $LOG.summary
