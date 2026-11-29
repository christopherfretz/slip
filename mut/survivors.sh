#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211
D=/Volumes/AgentWork/slip-helper/.build/review-211
cd $W || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-211
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
for m in "$@"; do
  python3 -I $D/mut/mutants.py $m > /dev/null || exit 1
  case $m in R5*|R6*) cargo test -p slip_digest --lib > $D/mut/$m-lib2.log 2>&1; echo "### status $?" >> $D/mut/$m-lib2.log;; esac
  $D/tools/run.sh mut-$m equal
  git checkout -- crates/slip_digest/src
done
git status --short > $D/mut/survivors.status
echo SURV-DONE >> $D/mut/survivors.status
