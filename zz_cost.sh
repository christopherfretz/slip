#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-208b
LOG=$1
: > $LOG
for t in zz_cost_a zz_cost_b zz_cost_c zz_cost_d zz_cost_linear_w66 zz_cost_rewalk; do
  for n in 66 600 2000; do
    if [ $t = zz_cost_linear_w66 ] && [ $n != 66 ]; then continue; fi
    ZZN=$n timeout 600 cargo test -q -p slip_digest --test zz_208b $t -- --exact --nocapture --test-threads=1 2>&1 | grep -E "ZZCOST|panicked|FAILED" >> $LOG
    echo "rc=$? $t $n" >> $LOG
  done
done
echo ALLDONE >> $LOG
