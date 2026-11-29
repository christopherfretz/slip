#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-172c
mkdir -p $SLIP_TEST_ROOT
M=/Volumes/AgentWork/slip-helper/.build/review-172/c/mut
S=$M/summary.txt
for m in "$@"; do
  if [ "$m" != BASE ]; then
    python3 -I $M/apply.py $m > $M/$m.log 2>&1 || { echo "$m APPLY-FAILED" >> $S; git checkout -- crates/slip_digest/src; continue; }
  else : > $M/$m.log; fi
  git diff --stat -- crates/slip_digest/src >> $M/$m.log
  cargo test -p slip_digest --test rules --test owned_lists --no-fail-fast >> $M/$m.log 2>&1; r1=$?
  cargo test -p slip_digest --lib owned_lists >> $M/$m.log 2>&1; r2=$?
  git checkout -- crates/slip_digest/src
  grep -oE '^rules/[^ ]+: \[[^]]*\]' $M/$m.log | sort -u > $M/$m.dirs
  echo "$m rules+owned_lists=$r1 lib=$r2 faildirs=$(wc -l < $M/$m.dirs) $(grep -E '^test result' $M/$m.log | tr '\n' ' ')" >> $S
done
git status --short | grep -v '^??' >> $S
echo DONE >> $S
