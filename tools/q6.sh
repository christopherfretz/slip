#!/bin/bash
# usage: q6.sh LABEL [targets...] -- runs test targets one cargo at a time in rev-106b, with wall times
L=$1; shift; LOG=/Volumes/AgentWork/slip-helper/.build/review-106/d/logs/q6_$L
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b && source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-106d
mkdir -p $SLIP_TEST_ROOT
echo "head $(git rev-parse --short HEAD) dirty=$(git status --porcelain -uno | wc -l)" > $LOG.summary
T=("$@"); [ ${#T[@]} -eq 0 ] && T=("slip_digest --lib" "slip_digest --test indeterminate" "slip_digest --test tables" "slip_digest --test differ" "slip_digest --test equal" "slip_digest --test owned_lists" "slip_cli --test pitfalls")
for t in "${T[@]}"; do
  n=$(echo $t | tr ' ' '_' | tr -d '-'); s=$(date +%s.%N)
  timeout 2400 cargo test -p $t > $LOG.$n.log 2>&1; rc=$?; e=$(date +%s.%N)
  echo "$t rc=$rc wall=$(python3 -c "print(round($e - $s, 1))")s $(grep -h '^test result' $LOG.$n.log | tr '\n' ' ')" >> $LOG.summary
done
echo Q6DONE >> $LOG.summary
