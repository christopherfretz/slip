#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-172c SLIP_DIGEST_ONLY=zz_c_r
M=/Volumes/AgentWork/slip-helper/.build/review-172/c/mut
for m in "$@"; do
  if [ "$m" != BASE ]; then python3 -I $M/apply.py $m > $M/r_$m.log 2>&1; else : > $M/r_$m.log; fi
  cargo test -p slip_digest --test rules >> $M/r_$m.log 2>&1
  git checkout -- crates/slip_digest/src
  echo "$m done" >> $M/r_summary.txt
done
git status --short | grep -v '^??' >> $M/r_summary.txt
echo DONE >> $M/r_summary.txt
