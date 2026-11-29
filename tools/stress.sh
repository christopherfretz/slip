#!/bin/bash
# usage: stress.sh LABEL -- times the stress probe 3 times in the rev-106b worktree, then removes it
L=$1; LOG=/Volumes/AgentWork/slip-helper/.build/review-106/c/logs/stress_$L
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b && source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-106c
cp -r /Volumes/AgentWork/slip-helper/.build/review-106/c/probes_eq/zz_stress_lambda_typedef crates/slip_digest/tests/equal/_/
: > $LOG.summary
for i in 1 2 3; do s=$(date +%s.%N); SLIP_DIGEST_ONLY=zz_stress timeout 900 cargo test -p slip_digest --test equal > $LOG.$i.log 2>&1; rc=$?; e=$(date +%s.%N)
 echo "run $i rc=$rc wall=$(python3 -c "print(round($e - $s, 1))")s $(grep -h 'finished in' $LOG.$i.log)" >> $LOG.summary; done
rm crates/slip_digest/tests/equal/_/zz_stress_lambda_typedef/t.cpp && rmdir crates/slip_digest/tests/equal/_/zz_stress_lambda_typedef
echo STRESSDONE >> $LOG.summary
