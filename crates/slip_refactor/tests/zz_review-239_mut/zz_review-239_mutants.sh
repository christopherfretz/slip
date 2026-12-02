#!/bin/bash
# usage: mutants.sh NAME... ; each mutant alone (ZZ_D env for P1), logs in mut/logs, summary in mut/mutants.log
WT=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-239
N=/Volumes/AgentWork/slip-helper/.build/review-239/mut
mkdir -p $N/logs
cd $WT
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review239
for CUR in "$@"; do
  f=$(python3 -I $N/mutate2.py $CUR $WT) || { echo "$CUR APPLY-FAIL" >> $N/mutants.log; continue; }
  h0=$(git show HEAD:$f | sha256sum | cut -c1-16)
  git diff --stat >> $N/mutants.log
  log=$N/logs/mut-$CUR${ZZ_D:+-D$ZZ_D}.log
  cargo test -p slip_refactor --test relocate_fold -- growth_1600_vs_25600 --nocapture > $log 2>&1
  rc=$?
  md=$(grep -o "MF-D growth [a-z0-9_]*\|pp_barrier_checks [0-9]*->[0-9]* ([0-9.]*x)\|total [0-9]*->[0-9]* ([0-9.]*x)\|median=Some([0-9.]*)x\|panicked at\|test fold_[a-z0-9_]* \.\.\. [A-Za-z]*" $log | tr '\n' ' ')
  if grep -q "^error\[\|error: could not compile" $log; then echo "$CUR${ZZ_D:+-D$ZZ_D} BUILD-FAIL" >> $N/mutants.log;
  elif [ $rc -eq 0 ]; then echo "$CUR${ZZ_D:+-D$ZZ_D} SURVIVED(pass) $md" >> $N/mutants.log;
  else echo "$CUR${ZZ_D:+-D$ZZ_D} KILLED(rc=$rc) $md" >> $N/mutants.log; fi
  git checkout -- $f
  h1=$(sha256sum $f | cut -c1-16)
  if [ "$h1" = "$h0" ]; then echo "$CUR restored hash-ok $h1" >> $N/mutants.log; else echo "$CUR RESTORE-MISMATCH $h1" >> $N/mutants.log; fi
done
echo DONE >> $N/mutants.log
