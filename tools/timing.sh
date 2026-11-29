#!/bin/bash
# usage: timing.sh LABEL -- times typedef-alignment-bound and the two stress probes (3 runs each), SLIP_DIGEST_TIMES=1
L=$1; LOG=/Volumes/AgentWork/slip-helper/.build/review-106/d/logs/timing_$L
WT=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b
cd $WT && source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-106d SLIP_DIGEST_TIMES=1
: > $LOG.summary
for i in 1 2 3; do SLIP_DIGEST_ONLY=typedef-alignment-bound timeout 900 cargo test -p slip_digest --test indeterminate -- --nocapture > $LOG.tab.$i.log 2>&1; echo "tab run $i rc=$? $(grep -h 'ms  indeterminate/_/typedef-alignment-bound' $LOG.tab.$i.log)" >> $LOG.summary; done
for P in zz_stress_decltype_call zz_stress_decltype_call6k; do
  cp -r /Volumes/AgentWork/slip-helper/.build/review-106/c/probes_eq/$P crates/slip_digest/tests/equal/_/
  for i in 1 2 3; do SLIP_DIGEST_ONLY=$P timeout 900 cargo test -p slip_digest --test equal -- --nocapture > $LOG.$P.$i.log 2>&1; echo "$P run $i rc=$? $(grep -h "ms  equal/_/$P\$" $LOG.$P.$i.log) $(grep -h 'failed' $LOG.$P.$i.log | head -2 | tr '\n' ' ')" >> $LOG.summary; done
  git clean -fdx -q crates/slip_digest/tests/equal/_/$P/
done
echo TIMINGDONE >> $LOG.summary
